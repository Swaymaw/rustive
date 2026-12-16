use std::{
    ffi::{c_void, OsStr},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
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

#[cfg(unix)]
fn owner_alive(owner: u32) -> bool {
    unsafe extern "C" {
        fn getppid() -> std::ffi::c_int;
    }
    unsafe { getppid() as u32 == owner }
}
#[cfg(not(unix))]
fn owner_alive(_: u32) -> bool {
    true
}

fn main() -> io::Result<()> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or(io::ErrorKind::InvalidInput)?,
    );
    let owner = std::env::args()
        .nth(2)
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or(io::ErrorKind::InvalidInput)?;
    let request = root.join("request");
    let mut state = __wb_env::State::new();
    post(&root, "ready", b"1")?;
    let mut seq = 1u64;
    loop {
        if !owner_alive(owner) {
            return Ok(());
        }
        let payload = match fs::read_to_string(&request) {
            Ok(payload) => payload,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !root.is_dir() {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(3));
                continue;
            }
            Err(e) => return Err(e),
        };
        fs::remove_file(&request)?;
        let mut parts = payload.split_whitespace();
        let Some(n) = parts.next().and_then(|s| s.parse::<u64>().ok()) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Malformed resident request",
            ));
        };
        if n != seq {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Resident request out of sequence",
            ));
        }
        let method = parts.next();
        if method == Some("quit") {
            return Ok(());
        }
        let result = match method {
            Some("run") => {
                let name = format!(
                    "{}__wb_cell_{seq}{}",
                    std::env::consts::DLL_PREFIX,
                    std::env::consts::DLL_SUFFIX
                );
                let path = root.join("cells").join(name);
                match load(path.as_os_str()) {
                    Ok(entry) => unsafe { entry((&mut state as *mut __wb_env::State).cast()) },
                    Err(e) => {
                        eprintln!("Resident loader: {e}");
                        3
                    }
                }
            }
            Some("forget") => {
                for key in parts {
                    let key = key
                        .parse::<usize>()
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                    drop(state.take(key));
                }
                0
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Unknown resident request",
                ))
            }
        };
        io::stdout().flush()?;
        io::stderr().flush()?;
        post(&root, &format!("complete-{seq}"), result.to_string())?;
        seq = seq.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
    }
}
