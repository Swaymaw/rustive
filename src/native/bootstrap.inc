use std::{
    ffi::{c_void, OsStr},
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

type Entry = unsafe extern "C" fn(*mut c_void) -> i32;

#[cfg(unix)]
fn load(path: &OsStr) -> Result<Entry, String> {
    use std::ffi::{c_char, c_int, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    #[cfg_attr(not(target_os = "macos"), link(name = "dl"))]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    fn error() -> String {
        let err = unsafe { dlerror() };
        if err.is_null() {
            "Unknown loader error".to_owned()
        } else {
            unsafe { CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned()
        }
    }
    let name = CString::new(path.as_bytes()).map_err(|e| e.to_string())?;
    let handle = unsafe {
        dlopen(name.as_ptr(), 2 /* RTLD_NOW */)
    };
    if handle.is_null() {
        return Err(error());
    }
    unsafe {
        dlerror();
    }
    let ptr = unsafe { dlsym(handle, c"__wb_run".as_ptr()) };
    if ptr.is_null() {
        return Err(error());
    }
    // Intentionally never dlclose: slots can contain drop glue defined in a
    // previous module, even after another cell has been compiled and run.
    Ok(unsafe { std::mem::transmute::<*mut c_void, Entry>(ptr) })
}

#[cfg(windows)]
fn load(path: &OsStr) -> Result<Entry, String> {
    use std::{ffi::c_char, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    let name: Vec<_> = path.encode_wide().chain([0]).collect();
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    if module.is_null() {
        return Err(io::Error::last_os_error().to_string());
    }
    let ptr = unsafe { GetProcAddress(module, c"__wb_run".as_ptr()) };
    if ptr.is_null() {
        return Err(io::Error::last_os_error().to_string());
    }
    // Keep every loaded module alive until the worker process exits.
    Ok(unsafe { std::mem::transmute::<*mut c_void, Entry>(ptr) })
}

fn post(root: &Path, name: &str, value: impl AsRef<[u8]>) -> io::Result<()> {
    let temp = root.join(format!("{name}.tmp"));
    fs::write(&temp, value)?;
    fs::rename(temp, root.join(name))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

// Requests arrive one per line on stdin, so an idle worker blocks instead of
// polling. When the supervisor exits (even abnormally) stdin closes and the
// worker exits with it. Completion is reported through `complete-N`, because
// stdout and stderr belong to the notebook's own output.
fn main() -> io::Result<()> {
    let root = PathBuf::from(std::env::args_os().nth(1).ok_or(io::ErrorKind::InvalidInput)?);
    let cells = root.join("cells");
    let mut state = __wb_env::State::new();
    let mut seq = 1u64;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut parts = line.split_whitespace();
        if parts.next().and_then(|s| s.parse::<u64>().ok()) != Some(seq) {
            return Err(invalid("Resident request out of sequence"));
        }
        let result = match parts.next() {
            Some("quit") => return Ok(()),
            Some("run") => {
                let name = parts.next().ok_or_else(|| invalid("Missing cell module"))?;
                if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    return Err(invalid("Invalid cell module name"));
                }
                let file = format!(
                    "{}{name}{}",
                    std::env::consts::DLL_PREFIX,
                    std::env::consts::DLL_SUFFIX
                );
                match load(cells.join(file).as_os_str()) {
                    Ok(entry) => unsafe { entry((&mut state as *mut __wb_env::State).cast()) },
                    Err(e) => {
                        eprintln!("Resident loader: {e}");
                        3
                    }
                }
            }
            Some("forget") => {
                for key in parts {
                    state.forget(key.parse::<usize>().map_err(|_| invalid("Invalid cell"))?);
                }
                0
            }
            _ => return Err(invalid("Unknown resident request")),
        };
        io::stdout().flush()?;
        io::stderr().flush()?;
        post(&root, &format!("complete-{seq}"), result.to_string())?;
        seq = seq.checked_add(1).ok_or_else(|| invalid("Too many requests"))?;
    }
    Ok(())
}
