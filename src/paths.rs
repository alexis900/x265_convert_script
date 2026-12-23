//! Resolution of repository/installation paths for config, profiles and version.

use std::env;
use std::path::{Path, PathBuf};

/// Resolve the installation/repository root that contains `src/config/preferences.conf`.
pub fn share_path() -> PathBuf {
    if let Some(override_path) = env::var_os("X265_CONVERT_HOME") {
        if !override_path.is_empty() {
            return PathBuf::from(override_path);
        }
    }

    let config_rel = Path::new("src/config/preferences.conf");

    if let Ok(exe) = env::current_exe() {
        let exe = exe.canonicalize().unwrap_or(exe);
        if exe.parent() == Some(Path::new("/usr/local/bin")) {
            let installed = PathBuf::from("/usr/local/share/x265_convert_script");
            if installed.join(config_rel).is_file() {
                return installed;
            }
        }
        if exe.parent() == Some(Path::new("/usr/bin")) {
            let installed = PathBuf::from("/usr/share/x265_convert_script");
            if installed.join(config_rel).is_file() {
                return installed;
            }
        }
        for ancestor in exe.ancestors().skip(1) {
            if ancestor.join(config_rel).is_file() {
                return ancestor.to_path_buf();
            }
        }
    }

    if let Ok(cwd) = env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join(config_rel).is_file() {
                return ancestor.to_path_buf();
            }
        }
    }

    for root in ["/usr/local/share", "/usr/share"] {
        let installed = PathBuf::from(root).join("x265_convert_script");
        if installed.join(config_rel).is_file() {
            return installed;
        }
    }

    PathBuf::from(".")
}

/// Path of preferences.conf under a share root.
pub fn preferences_path(share: &Path) -> PathBuf {
    share.join("src/config/preferences.conf")
}

/// Path of the encoding profiles directory.
pub fn profiles_dir(share: &Path) -> PathBuf {
    share.join("src/profiles")
}

/// Path of the plugins directory.
pub fn plugins_dir(share: &Path) -> PathBuf {
    share.join("plugins")
}

/// Path of the version metadata file.
pub fn version_path(share: &Path) -> PathBuf {
    share.join("src/version")
}
