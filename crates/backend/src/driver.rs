//! Isolates native work in a child and publishes only a validated, fully linked program.

#![expect(
    clippy::result_large_err,
    reason = "The build boundary carries the diagnostic and exit status by value."
)]

use std::fs::{self, DirBuilder, File};
use std::io::{self, BufReader, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use plan::{Plan, Profile};
use report::Diagnostic;

use crate::wire::{self, Reply, Request};

/// The user-facing diagnostic and status for an unsuccessful build.
#[derive(Debug)]
pub struct Failure {
    pub diagnostic: Diagnostic,
    pub exit: u8,
}

impl Failure {
    fn new(code: &'static str, exit: u8, message: impl Into<String>) -> Self {
        Self {
            diagnostic: Diagnostic::error(code, message),
            exit,
        }
    }

    fn cause(mut self, error: impl ToString) -> Self {
        self.diagnostic.cause = Some(error.to_string());
        self
    }
}

/// Last complete events received from the child, even if it stopped mid-response.
#[derive(Default)]
struct Progress {
    pass: Option<String>,
    function: Option<String>,
}

impl Progress {
    fn read_reply(&mut self, mut from: impl Read) -> io::Result<Reply> {
        loop {
            let tag = wire::read_tag(&mut from)?;
            if tag != wire::STEP {
                let reply = Reply::read(tag, &mut from)?;
                if from.read(&mut [0])? != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "extra child output",
                    ));
                }
                return Ok(reply);
            }
            let event = wire::read_text(&mut from)?;
            if let Some(pass) = event.strip_prefix("pass ") {
                self.pass = Some(pass.into());
            } else if let Some(function) = event.strip_prefix("function ") {
                self.function = Some(function.into());
            }
        }
    }

    fn interrupted(&self, status: impl std::fmt::Display) -> Failure {
        let mut message = String::from("Native compiler child did not return a complete answer");
        if let Some(function) = &self.function {
            message.push_str(" at function ");
            message.push_str(function);
        }
        if let Some(pass) = &self.pass {
            message.push_str(" during pass ");
            message.push_str(pass);
        }
        Failure::new("M9001", 3, format!("{message}: {status}"))
    }
}

fn installation(executable: &Path) -> PathBuf {
    executable
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("/"))
        .join("lib")
}

/// Run the hidden compiler child. This is the only entry that loads the library.
pub fn lower_child(executable: &Path) -> io::Result<()> {
    #[cfg(feature = "testing")]
    let library = "libmedusa_backend_testing.so";
    #[cfg(not(feature = "testing"))]
    let library = "libmedusa_backend.so";
    let path = installation(executable).join(library);
    let request = Request::read(io::stdin().lock())?;
    let mut out = io::stdout().lock();
    let reply = crate::native::lower(&path, &request, &mut out)?;
    reply.write(&mut out)
}

fn first_diagnostic(bytes: &[u8]) -> String {
    let first = String::from_utf8_lossy(bytes);
    first
        .lines()
        .next()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|object| object.get("message")?.as_str().map(str::to_owned))
                .unwrap_or_else(|| line.to_owned())
        })
        .unwrap_or_else(|| "native compiler gave no reason".into())
}

fn lower(executable: &Path, plan: &Plan) -> Result<Vec<u8>, Failure> {
    let request = Request {
        triple: plan.contract.triple.clone(),
        cpu: plan.contract.cpu.clone(),
        module: plan.module.clone(),
        optimize: u8::try_from(plan.optimize)
            .map_err(|error| Progress::default().interrupted(error))?,
        debug_info: u8::from(plan.debug_info),
    };
    let mut child = Command::new(executable)
        .arg("__lower")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| Progress::default().interrupted(error))?;
    let sent = request.write(child.stdin.take().expect("piped child input"));
    let mut progress = Progress::default();
    let reply = progress.read_reply(BufReader::new(
        child.stdout.take().expect("piped child output"),
    ));
    let status = child.wait().map_err(|error| progress.interrupted(error))?;
    if !status.success() {
        return Err(progress.interrupted(status));
    }
    sent.map_err(|error| progress.interrupted(status).cause(error))?;
    match reply.map_err(|error| progress.interrupted(status).cause(error))? {
        Reply::Compiled {
            llvm,
            artifact,
            metadata,
            diagnostics,
        } => {
            if !diagnostics.is_empty() {
                return Err(Failure::new(
                    "M6005",
                    3,
                    "Native compiler returned unexpected diagnostics",
                )
                .cause(first_diagnostic(&diagnostics)));
            }
            // @spec FR-35 — only an artifact checked against the Rust plan reaches the linker.
            crate::validate::validate_for_llvm(plan, &artifact, &metadata, Some(&llvm)).map_err(
                |diagnostic| Failure {
                    diagnostic,
                    exit: 3,
                },
            )?;
            Ok(artifact)
        }
        Reply::Missing(message) => Err(Failure::new("M6003", 2, message)),
        Reply::Version(message) => Err(Failure::new("M6001", 3, message)),
        Reply::Refused(diagnostics) => {
            Err(
                Failure::new("M6005", 3, "Native compiler refused the module")
                    .cause(first_diagnostic(&diagnostics)),
            )
        }
    }
}

/// A private staging directory on the same filesystem as the destination.
struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        for _ in 0..32 {
            let name = format!(
                ".thin-{}-{}",
                process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = parent.join(name);
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot reserve a temporary folder",
        ))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn required(path: PathBuf) -> Result<PathBuf, Failure> {
    if path.is_file() {
        Ok(path)
    } else {
        Err(Failure::new(
            "M6003",
            2,
            format!("Cannot find {}", path.display()),
        ))
    }
}

/// The published path and the exact file built, even if another build replaces that path.
#[derive(Debug)]
pub struct BuiltProgram {
    pub path: PathBuf,
    pub file: File,
}

fn link(executable: &Path, artifact: &[u8], profile: Profile) -> Result<BuiltProgram, Failure> {
    let lib = installation(executable);
    let linker = required(lib.join("ld.lld"))?;
    let runtime = required(lib.join("medusa/libruntime.a"))?;
    let sysroot = lib.join("sysroot/x86_64-linux");
    let [start, init, fini, libc, nonshared, unwinder] = [
        "Scrt1.o",
        "crti.o",
        "crtn.o",
        "libc.so.6",
        "libc_nonshared.a",
        "libgcc_s.so.1",
    ]
    .map(|name| required(sysroot.join(name)));
    let sysroot_files = [start?, init?, libc?, nonshared?, unwinder?, fini?];

    let profile = match profile {
        Profile::Dev => "dev",
        Profile::Release => "release",
    };
    let parent = Path::new("target").join(profile).join("x86_64-linux");
    let cannot_write = |error: io::Error| {
        Failure::new("M8003", 2, format!("Cannot write in {}", parent.display())).cause(error)
    };
    fs::create_dir_all(&parent).map_err(cannot_write)?;
    let staging = Staging::new(&parent).map_err(cannot_write)?;
    let object = staging.0.join("program.o");
    let temporary = staging.0.join("thin");
    fs::write(&object, artifact).map_err(cannot_write)?;
    let failed = |error: String| {
        Failure::new("M6004", 3, format!("{} failed", linker.display())).cause(error)
    };
    let linked = Command::new(&linker)
        .args([
            "-pie",
            "--gc-sections",
            "-z",
            "noexecstack",
            "--dynamic-linker",
            "/lib64/ld-linux-x86-64.so.2",
            "-o",
        ])
        .arg(&temporary)
        .args(&sysroot_files[..2])
        .arg(&object)
        .arg(&runtime)
        .args(&sysroot_files[2..])
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !linked.status.success() {
        return Err(failed(String::from_utf8_lossy(&linked.stderr).into_owned()));
    }
    let destination = parent.join("thin");
    let file = File::open(&temporary).map_err(|error| {
        Failure::new(
            "M8003",
            2,
            format!("Cannot open linked program {}", destination.display()),
        )
        .cause(error)
    })?;
    fs::rename(&temporary, &destination).map_err(cannot_write)?;
    Ok(BuiltProgram {
        path: destination,
        file,
    })
}

/// Lower, validate and atomically replace the program in its profile directory.
pub fn build(executable: &Path, plan: &Plan, profile: Profile) -> Result<BuiltProgram, Failure> {
    let artifact = lower(executable, plan)?;
    link(executable, &artifact, profile)
}
