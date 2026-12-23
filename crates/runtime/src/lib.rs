//! The runtime that is linked into every compiled program.

use std::ffi::{CStr, c_char, c_void};
use std::fmt::Write as _;
use std::{io, process, slice};

/// A fixed source operation and its trap text, in the runtime C ABI.
#[repr(C)]
pub struct Place {
    pub check: *const c_char,
    pub operation: *const c_char,
    pub file: *const c_char,
    pub line: u32,
    pub column: u32,
}

/// One trap value, with the least significant word first.
#[repr(C)]
pub struct Value {
    pub kind: u32,
    pub bits: [u64; 2],
}

unsafe extern "C" {
    fn write(fd: i32, buffer: *const c_void, size: usize) -> isize;
}

#[unsafe(no_mangle)]
pub static md_rt_version_1: u8 = 1;

#[unsafe(no_mangle)]
pub extern "C" fn md_rt_main(
    _argc: i32,
    _argv: *mut *mut c_char,
    entry: extern "C" fn() -> i32,
) -> i32 {
    entry()
}

fn write_once(fd: i32, bytes: &[u8]) -> io::Result<usize> {
    loop {
        // SAFETY: `bytes` borrows the whole readable range for this synchronous call.
        let count = unsafe { write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if count >= 0 {
            return Ok(count as usize);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Write the bytes without user-space buffering, returning nonzero on failure.
///
/// # Safety
/// For a positive length, `data` must name that many readable, initialized bytes
/// and they must stay readable and unchanged for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn md_rt_write(stream: u32, data: *const u8, len: i64) -> i32 {
    let Ok(len) = usize::try_from(len) else {
        return -1;
    };
    if !matches!(stream, 1 | 2) || len > isize::MAX as usize {
        return -1;
    }
    if len == 0 {
        return 0;
    }
    if data.is_null() {
        return -1;
    }
    // SAFETY: The caller supplies a readable range; the length fits in isize.
    let mut rest = unsafe { slice::from_raw_parts(data, len) };
    while !rest.is_empty() {
        match write_once(stream as i32, rest) {
            Ok(count) if count != 0 => rest = &rest[count..],
            _ => return -1,
        }
    }
    0
}

impl Value {
    fn display_into(&self, out: &mut String) {
        let [low, high] = self.bits;
        let wide = || (u128::from(high) << 64) | u128::from(low);
        let _ = match self.kind {
            0 => write!(out, "{}", low as i64),
            1 => write!(out, "{low}"),
            2 => write!(out, "{}", f64::from_bits(low)),
            3 => out.write_str(if low == 0 { "False" } else { "True" }),
            4 => write!(
                out,
                "{}",
                char::from_u32(low as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
            ),
            5 => write!(out, "{}", wide() as i128),
            6 => write!(out, "{}", wide()),
            _ => out.write_str("<unknown value>"),
        };
    }
}

/// Print the trap in one piece, then abort the program.
///
/// # Safety
/// `place` and its three NUL-terminated strings must stay valid and readable.
/// If `count` is nonzero, `values` must point to that many initialized values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn md_rt_trap(place: *const Place, values: *const Value, count: u64) -> ! {
    if place.is_null()
        || (count != 0 && values.is_null())
        || count > (isize::MAX as usize / size_of::<Value>()) as u64
    {
        let _ = write_once(2, b"trap: invalid runtime trap arguments\n");
        process::abort();
    }
    // SAFETY: The compiler supplies the place and its strings in static storage.
    let (place, check, operation, file) = unsafe {
        let place = &*place;
        (
            place,
            CStr::from_ptr(place.check).to_string_lossy(),
            CStr::from_ptr(place.operation).to_string_lossy(),
            CStr::from_ptr(place.file).to_string_lossy(),
        )
    };
    let values = if count == 0 {
        &[]
    } else {
        // SAFETY: The caller owns the values for the duration of the call.
        unsafe { slice::from_raw_parts(values, count as usize) }
    };
    let mut message = String::from("trap: ");
    let mut pieces = check.split("{}");
    message.push_str(pieces.next().unwrap_or_default());
    for (i, piece) in pieces.enumerate() {
        if let Some(value) = values.get(i) {
            value.display_into(&mut message);
        } else {
            message.push_str("{}");
        }
        message.push_str(piece);
    }
    let _ = write!(
        message,
        ", in {operation}\n  --> {file}:{}:{}\n",
        place.line, place.column
    );
    let _ = write_once(2, message.as_bytes());
    process::abort();
}
