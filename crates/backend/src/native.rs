//! Loads the C ABI only inside the native compiler child and owns its output.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{self, NonNull};
use std::{panic, slice};

use crate::validate::{LLVM_MAJOR, LLVM_MINOR};
use crate::wire::{self, Reply, Request};

const ABI_VERSION: u32 = 1;
const IR_VERSION: u32 = 1;
const OK: u32 = 0;
const VERSION: u32 = 1;

#[cfg(feature = "testing")]
fn requested_abi() -> u32 {
    std::env::var("MEDUSA_TEST_FAULT")
        .ok()
        .and_then(|fault| fault.strip_prefix("abi-version:")?.parse().ok())
        .unwrap_or(ABI_VERSION)
}

#[cfg(not(feature = "testing"))]
fn requested_abi() -> u32 {
    ABI_VERSION
}

/// A borrowed C ABI byte range, valid only during the call that delivers it.
#[repr(C)]
struct View {
    data: *const u8,
    len: usize,
}

impl View {
    fn of(text: &str) -> Self {
        Self {
            data: text.as_ptr(),
            len: text.len(),
        }
    }

    /// The caller must own the native result or be inside its active callback.
    unsafe fn bytes(&self) -> io::Result<&[u8]> {
        if self.len == 0 {
            Ok(&[])
        } else if self.data.is_null() || self.len > wire::MAX_BLOB {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid native view",
            ))
        } else {
            // SAFETY: The caller provides the live native view and the size fits in isize.
            Ok(unsafe { slice::from_raw_parts(self.data, self.len) })
        }
    }
}

/// Prefix initialized by the caller and filled by md_query.
#[repr(C)]
#[derive(Default)]
struct Info {
    size: u32,
    abi: u32,
    ir: u32,
    llvm_major: u32,
    llvm_minor: u32,
    llvm_patch: u32,
    has_x86_64: u32,
    has_nvptx: u32,
}

/// The request borrows its byte buffers and progress sink for the whole call.
#[repr(C)]
struct NativeRequest {
    size: u32,
    abi: u32,
    ir: u32,
    triple: View,
    cpu: View,
    optimize: u32,
    debug_info: u32,
    module: View,
    progress: Option<extern "C" fn(*mut c_void, View)>,
    user: *mut c_void,
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

/// The dynamic library remains loaded for as long as its functions or outputs are used.
struct Library(NonNull<c_void>);

impl Library {
    fn open(path: &Path) -> Result<Self, String> {
        const RTLD_NOW: c_int = 2;
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|error| error.to_string())?;
        // SAFETY: The path is NUL-terminated. RTLD_NOW resolves all references on open.
        NonNull::new(unsafe { dlopen(path.as_ptr(), RTLD_NOW) })
            .map(Self)
            .ok_or_else(loader_error)
    }

    fn symbol(&self, name: &CStr) -> Result<*mut c_void, String> {
        // SAFETY: The handle and the NUL-terminated name are live.
        let pointer = unsafe { dlsym(self.0.as_ptr(), name.as_ptr()) };
        NonNull::new(pointer)
            .map(NonNull::as_ptr)
            .ok_or_else(loader_error)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: This handle was opened once and all borrowed outputs have been released.
        unsafe { dlclose(self.0.as_ptr()) };
    }
}

fn loader_error() -> String {
    // SAFETY: The loader owns the returned C string until the next loader call.
    let pointer = unsafe { dlerror() };
    if pointer.is_null() {
        "dynamic loader gave no message".into()
    } else {
        // SAFETY: Non-null dlerror returns a valid NUL-terminated string.
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned()
    }
}

type ReadView = unsafe extern "C" fn(*const c_void) -> View;
type Release = unsafe extern "C" fn(*mut c_void);

/// Releases the result through its own library on success and every refusal path.
struct NativeOutput<'a> {
    _library: &'a Library,
    pointer: NonNull<c_void>,
    release: Release,
}

impl NativeOutput<'_> {
    fn read(&self, accessor: ReadView) -> io::Result<Vec<u8>> {
        // SAFETY: This output belongs to the same live library as its accessor.
        let view = unsafe { accessor(self.pointer.as_ptr()) };
        // SAFETY: The output and the borrowed view stay live until after the copy.
        Ok(unsafe { view.bytes()? }.to_vec())
    }
}

impl Drop for NativeOutput<'_> {
    fn drop(&mut self) {
        // SAFETY: The pointer was obtained from md_compile and has not been released.
        unsafe { (self.release)(self.pointer.as_ptr()) };
    }
}

/// Collects the first pipe error without unwinding through the C callback.
struct Progress<'a> {
    sink: &'a mut dyn Write,
    error: Option<io::Error>,
}

extern "C" fn progress(user: *mut c_void, step: View) {
    // SAFETY: md_compile calls synchronously with the live Progress we passed as `user`.
    let progress = unsafe { &mut *user.cast::<Progress<'_>>() };
    if progress.error.is_none() {
        let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            // SAFETY: The callback owns the view until it returns.
            let bytes = unsafe { step.bytes()? };
            progress.sink.write_all(&[wire::STEP])?;
            wire::write_blob(&mut progress.sink, bytes)?;
            progress.sink.flush()
        }));
        progress.error = result
            .unwrap_or_else(|_| Err(io::Error::other("native progress callback failed")))
            .err();
    }
}

pub(crate) fn lower(path: &Path, request: &Request, to: &mut impl Write) -> io::Result<Reply> {
    let library = match Library::open(path) {
        Ok(library) => library,
        Err(error) => {
            return Ok(Reply::Missing(format!(
                "Cannot load {}: {error}",
                path.display()
            )));
        }
    };

    // The types at each use below match medusa_backend.h. Resolve only md_query
    // until its version has established that the other signatures can be used.
    macro_rules! symbol {
        ($name:literal, $ty:ty) => {{
            let pointer = match library.symbol($name) {
                Ok(pointer) => pointer,
                Err(error) => {
                    return Ok(Reply::Version(format!(
                        "{} does not provide ABI {ABI_VERSION} symbol {}: {error}",
                        path.display(),
                        $name.to_string_lossy()
                    )));
                }
            };
            // SAFETY: The selected symbol and function pointer type match the public C ABI.
            unsafe { std::mem::transmute::<*mut c_void, $ty>(pointer) }
        }};
    }

    let query = symbol!(c"md_query", unsafe extern "C" fn(*mut Info) -> u32);
    let mut info = Info {
        size: size_of::<Info>() as u32,
        ..Info::default()
    };
    // SAFETY: `info` is writable and has the queried ABI size.
    if unsafe { query(&mut info) } != OK {
        return Ok(Reply::Version(format!(
            "{} refused ABI {ABI_VERSION} query",
            path.display()
        )));
    }
    if info.abi != ABI_VERSION || info.ir != IR_VERSION {
        return Ok(Reply::Version(format!(
            "{} reports ABI {} and IR {}; expected ABI {ABI_VERSION} and IR {IR_VERSION}",
            path.display(),
            info.abi,
            info.ir
        )));
    }
    let llvm = format!(
        "{}.{}.{}",
        info.llvm_major, info.llvm_minor, info.llvm_patch
    );
    if (info.llvm_major, info.llvm_minor) != (LLVM_MAJOR, LLVM_MINOR) {
        return Ok(Reply::Version(format!(
            "{} reports LLVM {llvm}; expected LLVM {LLVM_MAJOR}.{LLVM_MINOR}",
            path.display()
        )));
    }
    if info.has_x86_64 != 1 {
        return Ok(Reply::Refused(
            b"the library does not support x86-64".to_vec(),
        ));
    }

    let compile = symbol!(
        c"md_compile",
        unsafe extern "C" fn(*const NativeRequest, *mut *mut c_void) -> u32
    );
    let artifact = symbol!(c"md_output_artifact", ReadView);
    let metadata = symbol!(c"md_output_metadata", ReadView);
    let diagnostics = symbol!(c"md_output_diagnostics", ReadView);
    let release = symbol!(c"md_output_release", Release);
    let mut progress_sink = Progress {
        sink: to,
        error: None,
    };
    let input = NativeRequest {
        size: size_of::<NativeRequest>() as u32,
        abi: requested_abi(),
        ir: IR_VERSION,
        triple: View::of(&request.triple),
        cpu: View::of(&request.cpu),
        optimize: u32::from(request.optimize),
        debug_info: u32::from(request.debug_info),
        module: View::of(&request.module),
        progress: Some(progress),
        user: (&raw mut progress_sink).cast(),
    };
    let mut out = ptr::null_mut();
    // SAFETY: The request and its view data and progress sink remain live until return.
    let status = unsafe { compile(&input, &mut out) };
    let output = NonNull::new(out).map(|pointer| NativeOutput {
        _library: &library,
        pointer,
        release,
    });
    if let Some(error) = progress_sink.error {
        return Err(error);
    }
    if status == VERSION {
        return Ok(Reply::Version(format!(
            "{} refused ABI {} or IR {}; library reports ABI {} and IR {}",
            path.display(),
            input.abi,
            input.ir,
            info.abi,
            info.ir
        )));
    }
    if status != OK {
        let reason = match output {
            Some(output) => output.read(diagnostics)?,
            None => format!("md_compile returned status {status} without diagnostics").into_bytes(),
        };
        return Ok(Reply::Refused(reason));
    }
    let output = output
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing native output"))?;
    Ok(Reply::Compiled {
        llvm,
        artifact: output.read(artifact)?,
        metadata: output.read(metadata)?,
        diagnostics: output.read(diagnostics)?,
    })
}
