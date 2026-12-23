//! Linux extended-attribute helpers for user.larger and user.skip markers.

use std::ffi::{c_char, c_int, CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const ATTR_LARGER: &str = "user.larger";
const ATTR_SKIP: &str = "user.skip";

unsafe extern "C" {
    fn getxattr(path: *const c_char, name: *const c_char, value: *mut u8, size: usize) -> isize;
    fn setxattr(
        path: *const c_char,
        name: *const c_char,
        value: *const u8,
        size: usize,
        flags: c_int,
    ) -> c_int;
    fn removexattr(path: *const c_char, name: *const c_char) -> c_int;
    fn listxattr(path: *const c_char, list: *mut c_char, size: usize) -> isize;
}

fn path_and_name(path: &Path, name: &str) -> io::Result<(CString, CString)> {
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    let name = CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "attribute name contains NUL"))?;
    Ok((path, name))
}

/// Read an extended attribute value.
pub fn get(path: &Path, name: &str) -> io::Result<Vec<u8>> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: valid NUL-terminated strings and zero-sized query buffer.
    let size = unsafe { getxattr(c_path.as_ptr(), c_name.as_ptr(), std::ptr::null_mut(), 0) };
    if size < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut value = vec![0u8; size as usize];
    if value.is_empty() {
        return Ok(value);
    }
    // SAFETY: buffer is writable and length matches the previous getxattr query.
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

/// Set an extended attribute value, creating or replacing it.
pub fn set(path: &Path, name: &str, value: &[u8]) -> io::Result<()> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: all pointers are valid for the duration of the syscall.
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

/// Remove an extended attribute if present.
pub fn remove(path: &Path, name: &str) -> io::Result<()> {
    let (c_path, c_name) = path_and_name(path, name)?;
    // SAFETY: valid NUL-terminated path and attribute name.
    let result = unsafe { removexattr(c_path.as_ptr(), c_name.as_ptr()) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// List extended attribute names for a path.
pub fn list(path: &Path) -> io::Result<Vec<Vec<u8>>> {
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))?;
    // SAFETY: valid path and zero-sized query.
    let size = unsafe { listxattr(c_path.as_ptr(), std::ptr::null_mut(), 0) };
    if size < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut raw = vec![0u8; size as usize];
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    // SAFETY: raw is writable and has the size returned by listxattr.
    let read = unsafe { listxattr(c_path.as_ptr(), raw.as_mut_ptr().cast(), raw.len()) };
    if read < 0 {
        return Err(io::Error::last_os_error());
    }
    raw.truncate(read as usize);
    Ok(raw
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| part.to_vec())
        .collect())
}

fn check(path: &Path, name: &str) -> bool {
    matches!(get(path, name), Ok(value) if value == b"true")
}

/// Return true if user.larger is present.
pub fn check_xattr_larger(path: &Path) -> bool {
    check(path, ATTR_LARGER)
}

/// Return true if user.skip is present.
pub fn check_xattr_skip(path: &Path) -> bool {
    check(path, ATTR_SKIP)
}

/// Set user.larger on a file.
pub fn mark_xattr_larger(path: &Path) -> io::Result<()> {
    set(path, ATTR_LARGER, b"true")
}

/// Set user.skip on a file.
pub fn mark_xattr_skip(path: &Path) -> io::Result<()> {
    set(path, ATTR_SKIP, b"true")
}

/// Remove user.larger from a file.
pub fn clear_xattr_larger(path: &Path) -> io::Result<()> {
    remove(path, ATTR_LARGER)
}

/// Remove user.skip from a file.
pub fn clear_xattr_skip(path: &Path) -> io::Result<()> {
    remove(path, ATTR_SKIP)
}

#[allow(dead_code)]
/// Convert an OS attribute name to a UTF-8 String.
pub fn attr_name_from_os(name: &OsStr) -> io::Result<&str> {
    name.to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "attribute name is not UTF-8"))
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
        let path =
            std::env::temp_dir().join(format!("x265-xattr-test-{}-{nonce}", std::process::id()));
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        path
    }

    #[test]
    fn roundtrip_markers() {
        let path = temp_file();
        assert!(!check_xattr_larger(&path));
        mark_xattr_larger(&path).unwrap();
        assert!(check_xattr_larger(&path));
        assert!(list(&path).unwrap().iter().any(|n| n == b"user.larger"));
        clear_xattr_larger(&path).unwrap();
        assert!(!check_xattr_larger(&path));
        mark_xattr_skip(&path).unwrap();
        assert!(check_xattr_skip(&path));
        clear_xattr_skip(&path).unwrap();
        assert!(!check_xattr_skip(&path));
        fs::remove_file(path).unwrap();
    }
}
