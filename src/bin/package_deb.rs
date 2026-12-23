//! package_deb binary: builds the Debian package from release artifacts.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    if env::args().any(|arg| arg == "-h" || arg == "--help") {
        println!("Usage: package_deb");
        println!();
        println!("Builds target/deb/x265-convert-script_<version>-<channel>_all.deb");
        println!("after `cargo build --release`.");
        return ExitCode::SUCCESS;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_root = repo_root.join("src");
    let version_file = src_root.join("version");
    let version_text = fs::read_to_string(&version_file)
        .map_err(|error| format!("Could not read {}: {error}", version_file.display()))?;
    let package_name = assignment(&version_text, "PACKAGE_NAME")
        .unwrap_or_else(|| "x265-convert-script".to_string());
    let version = assignment(&version_text, "VERSION").ok_or("version file has no VERSION")?;
    let channel = assignment(&version_text, "CHANNEL").unwrap_or_else(|| "alpha".to_string());
    let architecture =
        assignment(&version_text, "ARCHITECTURE").unwrap_or_else(|| "all".to_string());
    let maintainer = assignment(&version_text, "MAINTAINER")
        .unwrap_or_else(|| "Maintainer <maintainer@example.com>".to_string());
    let description =
        assignment(&version_text, "DESCRIPTION").unwrap_or_else(|| "x265 convert tool".to_string());
    let dependencies =
        assignment(&version_text, "DEPENDENCIES").unwrap_or_else(|| "ffmpeg".to_string());

    let target_dir = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("target"));
    let release_dir = target_dir.join("release");
    for binary in ["convert_x265", "check_x265", "status_server"] {
        if !release_dir.join(binary).is_file() {
            return Err(format!(
                "Missing release binary {}; run `cargo build --release` first.",
                release_dir.join(binary).display()
            ));
        }
    }

    let staging_root = target_dir.join("deb-staging");
    if staging_root.exists() {
        fs::remove_dir_all(&staging_root)
            .map_err(|error| format!("Could not clean staging directory: {error}"))?;
    }
    let install_root = staging_root.as_path();
    let bin_dir = install_root.join("usr/local/bin");
    let share_base = install_root.join("usr/local/share/x265_convert_script");
    let share_src = share_base.join("src");
    let config_dir = share_src.join("config");
    let profiles_dir = share_src.join("profiles");
    let doc_dir = install_root.join("usr/share/doc/x265_convert_script");
    let man_dir = install_root.join("usr/share/man/man1");
    let metainfo_dir = install_root.join("usr/share/metainfo");
    for dir in [
        &bin_dir,
        &config_dir,
        &profiles_dir,
        &doc_dir,
        &man_dir,
        &metainfo_dir,
    ] {
        fs::create_dir_all(dir)
            .map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    }

    for binary in ["convert_x265", "check_x265", "status_server"] {
        let destination = bin_dir.join(binary);
        fs::copy(release_dir.join(binary), &destination)
            .map_err(|error| format!("Could not copy {binary}: {error}"))?;
        fs::set_permissions(&destination, fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("Could not chmod {binary}: {error}"))?;
    }

    copy_file(&version_file, &share_src.join("version"))?;
    copy_file(
        &src_root.join("config/preferences.conf"),
        &config_dir.join("preferences.conf"),
    )?;
    copy_dir_files(&src_root.join("profiles"), &profiles_dir)?;
    let web_dist = repo_root.join("web/dist");
    if web_dist.is_dir() {
        copy_dir_recursive(&web_dist, &share_base.join("web/dist"))?;
    }
    copy_file(&repo_root.join("README.md"), &doc_dir.join("README.md"))?;
    let development_doc = repo_root.join("docs/DEVELOPMENT.md");
    if development_doc.is_file() {
        copy_file(&development_doc, &doc_dir.join("DEVELOPMENT.md"))?;
    }
    copy_file(
        &src_root.join("packaging/convert_x265.1"),
        &man_dir.join("convert_x265.1"),
    )?;
    copy_file(
        &src_root.join("packaging/appdata.xml"),
        &metainfo_dir.join("x265_converter_script.appdata.xml"),
    )?;
    let plugins_source = repo_root.join("plugins");
    if plugins_source.is_dir() {
        let plugins_destination = share_base.join("plugins");
        fs::create_dir_all(&plugins_destination)
            .map_err(|error| format!("Could not create plugins directory: {error}"))?;
        copy_dir_files(&plugins_source, &plugins_destination)?;
    }

    let control_dir = staging_root.join("DEBIAN");
    fs::create_dir_all(&control_dir)
        .map_err(|error| format!("Could not create DEBIAN directory: {error}"))?;
    let control = format!(
        "Package: {package_name}\nVersion: {version}-{channel}\nSection: utils\nPriority: optional\nArchitecture: {architecture}\nDepends: {dependencies}\nMaintainer: {maintainer}\nDescription: {description}\n"
    );
    fs::write(control_dir.join("control"), control)
        .map_err(|error| format!("Could not write control file: {error}"))?;

    let build_dir = repo_root.join("target/deb");
    fs::create_dir_all(&build_dir)
        .map_err(|error| format!("Could not create build directory: {error}"))?;
    let deb_path = build_dir.join(format!(
        "{package_name}_{version}-{channel}_{architecture}.deb"
    ));

    let status = Command::new("dpkg-deb")
        .arg("--root-owner-group")
        .arg("--build")
        .arg(&staging_root)
        .arg(&deb_path)
        .status()
        .map_err(|error| format!("Could not run dpkg-deb: {error}"))?;
    if !status.success() {
        return Err(format!(
            "dpkg-deb failed with status {}",
            status.code().unwrap_or(-1)
        ));
    }
    println!("Package created: {}", deb_path.display());
    Ok(())
}

fn assignment(text: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix(&prefix) {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(value);
            return Some(value.trim().to_string());
        }
    }
    None
}

fn copy_dir_recursive(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("Could not create {}: {error}", destination.display()))?;
    let entries = fs::read_dir(source)
        .map_err(|error| format!("Could not read {}: {error}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("Could not read directory entry: {error}"))?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else if path.is_file() {
            copy_file(&path, &target)?;
        }
    }
    Ok(())
}

fn copy_file(source: &Path, destination: &Path) -> Result<(), String> {
    fs::copy(source, destination).map(|_| ()).map_err(|error| {
        format!(
            "Could not copy {} to {}: {error}",
            source.display(),
            destination.display()
        )
    })
}

fn copy_dir_files(source: &Path, destination: &Path) -> Result<(), String> {
    let entries = fs::read_dir(source)
        .map_err(|error| format!("Could not read {}: {error}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("Could not read profile entry: {error}"))?;
        let path = entry.path();
        if path.is_file() {
            copy_file(&path, &destination.join(entry.file_name()))?;
        }
    }
    Ok(())
}
