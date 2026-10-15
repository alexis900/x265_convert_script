use anyhow::Result;
use std::ffi::OsStr;
use std::path::Path;

const ATTR_LARGER: &str = "user.larger";
const ATTR_SKIP: &str = "user.skip";

pub fn check_xattr(path: &Path, attr: &str) -> Result<bool> {
    if let Some(value) = xattr::get(path, OsStr::new(attr))? {
        if value == b"true" {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn mark_xattr(path: &Path, attr: &str) -> Result<()> {
    xattr::set(path, OsStr::new(attr), b"true")?;
    Ok(())
}

pub fn clear_xattr(path: &Path, attr: &str) -> Result<()> {
    // ignoramos el error si no existe el atributo (igual que 2>/dev/null)
    let _ = xattr::remove(path, OsStr::new(attr));
    Ok(())
}

pub fn check_xattr_skip(path: &Path) -> bool {
    check_xattr(path, ATTR_SKIP).unwrap_or(false)
}

pub fn mark_xattr_skip(path: &Path) -> Result<()> {
    mark_xattr(path, ATTR_SKIP)
}

pub fn check_xattr_larger(path: &Path) -> bool {
    check_xattr(path, ATTR_LARGER).unwrap_or(false)
}

pub fn mark_xattr_larger(path: &Path) -> Result<()> {
    mark_xattr(path, ATTR_LARGER)
}

pub fn clear_xattr_larger(path: &Path) -> Result<()> {
    clear_xattr(path, ATTR_LARGER)
}
