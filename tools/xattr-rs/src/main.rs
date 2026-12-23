use std::env;
use std::ffi::{CString, OsStr, OsString, c_char};
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::process::ExitCode;

unsafe extern "C" {
    fn getxattr(path: *const c_char, name: *const c_char, value: *mut u8, size: usize) -> isize;
    fn setxattr(
        path: *const c_char,
        name: *const c_char,
        value: *const u8,
        size: usize,
        flags: i32,
    ) -> i32;
    fn removexattr(path: *const c_char, name: *const c_char) -> i32;
    fn listxattr(path: *const c_char, list: *mut c_char, size: usize) -> isize;
}

fn path_and_name(path: &Path, name: &OsStr) -> io::Result<(CString, CString)> {
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let name = CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "attribute name contains NUL"))?;
    Ok((path, name))
}

fn get(path: &Path, name: &OsStr) -> io::Result<Vec<u8>> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: valid NUL-terminated paths and pointers for the duration of the call.
    let size = unsafe { getxattr(c_path.as_ptr(), c_name.as_ptr(), std::ptr::null_mut(), 0) };
    if size < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut value = vec![0u8; size as usize];
    if value.is_empty() {
        return Ok(value);
    }
    // SAFETY: the buffer is writable and its length was returned by getxattr.
    let read = unsafe {
        getxattr(
            c_path.as_ptr(),
            c_name.as_ptr(),
            value.as_mut_ptr(),
            value.len(),
        )
    };
    if read < 0 {
        return Err(io::Error::last_os_error());
    }
    value.truncate(read as usize);
    Ok(value)
}

fn set(path: &Path, name: &OsStr, value: &[u8]) -> io::Result<()> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: both pointers are valid for the duration of the call.
    let result = unsafe {
        setxattr(
            c_path.as_ptr(),
            c_name.as_ptr(),
            value.as_ptr(),
            value.len(),
            0,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn remove(path: &Path, name: &OsStr) -> io::Result<()> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: valid NUL-terminated paths and pointers for the duration of the call.
    let result = unsafe { removexattr(c_path.as_ptr(), c_name.as_ptr()) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn list(path: &Path) -> io::Result<Vec<OsString>> {
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    // SAFETY: valid NUL-terminated path and null/zero for size query.
    let size = unsafe { listxattr(c_path.as_ptr(), std::ptr::null_mut(), 0) };
    if size < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut raw = vec![0u8; size as usize];
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    // SAFETY: the buffer is writable and its length was returned by listxattr.
    let read = unsafe { listxattr(c_path.as_ptr(), raw.as_mut_ptr().cast(), raw.len()) };
    if read < 0 {
        return Err(io::Error::last_os_error());
    }
    raw.truncate(read as usize);
    Ok(raw
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| OsString::from_vec(part.to_vec()))
        .collect())
}

fn usage(program: &OsStr) -> io::Result<()> {
    let mut err = io::stderr().lock();
    writeln!(
        err,
        "Usage: {} <option> <attribute> [value] <file>\n\nOptions:\n  -p, --print <attr> <file>        Print the value of an attribute\n  -w, --write <attr> <value> <file> Set an attribute value\n  -d, --delete <attr> <file>       Remove an attribute\n  -l, --list <file>                List attribute names\n  -h, --help                       Show this help",
        Path::new(program).display()
    )
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "xattr: {message}");
    ExitCode::from(1)
}

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_else(|| OsString::from("xattr"));
    let Some(option) = args.next() else {
        let _ = usage(&program);
        return ExitCode::from(2);
    };

    let option = option.to_string_lossy();
    match option.as_ref() {
        "-h" | "--help" => {
            let _ = usage(&program);
            ExitCode::SUCCESS
        }
        "-p" | "--print" => {
            let (Some(name), Some(file), None) = (args.next(), args.next(), args.next()) else {
                let _ = usage(&program);
                return ExitCode::from(2);
            };
            match get(Path::new(&file), &name) {
                Ok(value) => {
                    let mut out = io::stdout().lock();
                    if let Err(error) = out.write_all(&value).and_then(|_| out.write_all(b"\n")) {
                        return fail(error);
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => fail(format!(
                    "failed to get attribute {:?} on {:?}: {error}",
                    name, file
                )),
            }
        }
        "-w" | "--write" => {
            let (Some(name), Some(value), Some(file), None) =
                (args.next(), args.next(), args.next(), args.next())
            else {
                let _ = usage(&program);
                return ExitCode::from(2);
            };
            match set(Path::new(&file), &name, value.as_bytes()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(format!(
                    "failed to set attribute {:?} on {:?}: {error}",
                    name, file
                )),
            }
        }
        "-d" | "--delete" => {
            let (Some(name), Some(file), None) = (args.next(), args.next(), args.next()) else {
                let _ = usage(&program);
                return ExitCode::from(2);
            };
            match remove(Path::new(&file), &name) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(format!(
                    "failed to remove attribute {:?} on {:?}: {error}",
                    name, file
                )),
            }
        }
        "-l" | "--list" => {
            let (Some(file), None) = (args.next(), args.next()) else {
                let _ = usage(&program);
                return ExitCode::from(2);
            };
            match list(Path::new(&file)) {
                Ok(names) => {
                    let mut out = io::stdout().lock();
                    for name in names {
                        if let Err(error) = out
                            .write_all(name.as_bytes())
                            .and_then(|_| out.write_all(b"\n"))
                        {
                            return fail(error);
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => fail(format!("failed to list attributes on {:?}: {error}", file)),
            }
        }
        _ => {
            let _ = usage(&program);
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file() -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = env::temp_dir().join(format!("xattr-rs-test-{}-{nonce}", std::process::id()));
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        path
    }

    #[test]
    fn set_get_list_remove_roundtrip() {
        let path = temp_file();
        let name = OsStr::new("user.xattr_rs_test");
        assert_eq!(get(&path, name).unwrap_err().raw_os_error(), Some(61));
        set(&path, name, b"true").unwrap();
        assert_eq!(get(&path, name).unwrap(), b"true");
        assert!(list(&path).unwrap().iter().any(|n| n == name));
        remove(&path, name).unwrap();
        assert!(get(&path, name).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_nul_in_attribute_name() {
        let path = temp_file();
        let error = set(&path, OsStr::new("user.bad\0name"), b"true").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        fs::remove_file(path).unwrap();
    }
}
