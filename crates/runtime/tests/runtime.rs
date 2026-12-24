//! The runtime writes output, and a trap names check, values and place, then aborts.
//! Calls the runtime as compiled code does: through C declarations of its own.
//! @spec FR-35, NFR-2

extern crate runtime;

use std::ffi::{CStr, c_char};
use std::fs::OpenOptions;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixDatagram;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Output, Stdio};
use std::{env, ptr};

const SIGABRT: i32 = 6;

#[repr(C)]
struct Place {
    check: *const c_char,
    operation: *const c_char,
    file: *const c_char,
    line: u32,
    column: u32,
}

#[repr(C)]
struct Value {
    kind: u32,
    bits: [u64; 2],
}

unsafe extern "C" {
    static md_rt_version_1: u8;
    fn md_rt_trap(place: *const Place, values: *const Value, count: u64) -> !;
    fn md_rt_write(stream: u32, data: *const u8, len: i64) -> i32;
    fn md_rt_main(argc: i32, argv: *mut *mut c_char, entry: extern "C" fn() -> i32) -> i32;
}

fn write(stream: u32, text: &[u8]) -> i32 {
    // SAFETY: address and length belong to `text`.
    unsafe { md_rt_write(stream, text.as_ptr(), text.len() as i64) }
}

fn trap(check: &CStr, values: &[(u32, [u64; 2])]) -> ! {
    let place = Place {
        check: check.as_ptr(),
        operation: c"values[index]".as_ptr(),
        file: c"thin.dusa".as_ptr(),
        line: 2,
        column: 12,
    };
    let values: Vec<Value> = values
        .iter()
        .map(|&(kind, bits)| Value { kind, bits })
        .collect();
    // SAFETY: the place and the values live until the process ends.
    unsafe { md_rt_trap(&place, values.as_ptr(), values.len() as u64) }
}

const MIB: usize = 1 << 20;

/// What a child process does. This test program starts itself again for it.
fn child(role: &str) {
    match role {
        "write" => {
            assert_eq!(write(1, b"picked\n"), 0);
            assert_eq!(write(2, b"told\n"), 0);
            assert_eq!(write(1, b""), 0);
        }
        "write much" => assert_eq!(write(1, &vec![b'x'; MIB]), 0),
        "write and trap" => {
            assert_eq!(write(1, b"before"), 0); // no line end that would empty a buffer
            trap(c"assertion failed", &[]);
        }
        "full" => assert_ne!(write(2, b"told\n"), 0),
        "index" => trap(
            c"index {} is out of range for length {}",
            &[(0, [-4i64 as u64, 0]), (0, [3, 0])],
        ),
        "kinds" => trap(
            c"{} {} {} {} {} {}",
            &[
                (0, [i64::MIN as u64, 0]),
                (1, [u64::MAX, 0]),
                (2, [0.5f64.to_bits(), 0]),
                (3, [1, 0]),
                (5, [-2i64 as u64, u64::MAX]),
                (6, [0, 1]),
            ],
        ),
        "char" => trap(c"no digit: {}", &[(4, [0x20ac, 0])]),
        _ => panic!("unknown role {role}"),
    }
}

/// Runs only when the environment asks for a role.
#[test]
fn child_process() {
    if let Ok(role) = env::var("MEDUSA_RUNTIME_ROLE") {
        child(&role);
        std::process::exit(0);
    }
}

fn start(role: &str) -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "child_process", "--nocapture", "--quiet"])
        .env("MEDUSA_RUNTIME_ROLE", role);
    command
}

fn output(role: &str) -> Output {
    start(role).output().unwrap()
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

/// The harness of the child writes to the output as well, but not to the errors.
fn expect_trap(role: &str, message: &str) -> Output {
    let output = output(role);
    assert_eq!(output.status.signal(), Some(SIGABRT), "{role}");
    assert_eq!(text(&output.stderr), message, "{role}");
    output
}

#[test]
fn writes_to_output_and_errors() {
    let output = output("write");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).ends_with("picked\n"));
    assert_eq!(text(&output.stderr), "told\n");
}

#[test]
fn writes_everything_through_a_pipe() {
    let output = output("write much");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(output.stdout.ends_with(&vec![b'x'; MIB]));
}

/// On the errors, because the harness of the child writes to the output itself.
#[test]
fn reports_that_nothing_could_be_written() {
    let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
    let output = start("full").stderr(full).output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stdout));
}

#[test]
fn a_trap_names_check_values_and_place() {
    expect_trap(
        "index",
        "trap: index -4 is out of range for length 3, in values[index]\n  --> thin.dusa:2:12\n",
    );
}

#[test]
fn a_trap_writes_every_kind_of_value() {
    expect_trap(
        "kinds",
        "trap: -9223372036854775808 18446744073709551615 0.5 True -2 18446744073709551616, \
         in values[index]\n  --> thin.dusa:2:12\n",
    );
    expect_trap(
        "char",
        "trap: no digit: €, in values[index]\n  --> thin.dusa:2:12\n",
    );
}

#[test]
fn output_before_a_trap_is_not_lost() {
    let output = expect_trap(
        "write and trap",
        "trap: assertion failed, in values[index]\n  --> thin.dusa:2:12\n",
    );
    assert!(text(&output.stdout).ends_with("before"));
}

/// A datagram socket keeps every write apart, unlike a pipe.
#[test]
fn a_trap_is_written_in_one_piece() {
    let (reader, writer) = UnixDatagram::pair().unwrap();
    let status = start("index")
        .stdout(Stdio::null())
        .stderr(OwnedFd::from(writer))
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(SIGABRT));
    reader.set_nonblocking(true).unwrap();
    let mut first = [0; 512];
    let len = reader.recv(&mut first).unwrap();
    assert_eq!(
        text(&first[..len]),
        "trap: index -4 is out of range for length 3, in values[index]\n  --> thin.dusa:2:12\n"
    );
    assert!(reader.recv(&mut first).is_err(), "a second write");
}

#[test]
fn main_passes_on_the_status_of_the_entry() {
    extern "C" fn entry() -> i32 {
        42
    }
    // SAFETY: there are no arguments, and `entry` has the type of the contract.
    assert_eq!(unsafe { md_rt_main(0, ptr::null_mut(), entry) }, 42);
}

#[test]
fn has_the_symbol_of_its_version() {
    assert!(!(&raw const md_rt_version_1).is_null());
}
