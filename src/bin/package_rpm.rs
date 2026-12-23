//! package_rpm binary: builds the RPM package from release artifacts.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    if env::args().any(|arg| arg == "-h" || arg == "--help") {
        println!("Usage: package_rpm");
        println!();
        println!("Builds target/rpm/x265-convert-script-<version>-<release>.<arch>.rpm");
        println!("after `cargo build --release` and a built `web/dist`.");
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
    let release = assignment(&version_text, "RELEASE").unwrap_or_else(|| "1".to_string());
    let maintainer = assignment(&version_text, "MAINTAINER")
        .unwrap_or_else(|| "Maintainer <maintainer@example.com>".to_string());
    let description =
        assignment(&version_text, "DESCRIPTION").unwrap_or_else(|| "x265 convert tool".to_string());
    let license = assignment(&version_text, "LICENSE").unwrap_or_else(|| "MIT".to_string());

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

    let staging_root = target_dir.join("rpm-staging");
    if staging_root.exists() {
        fs::remove_dir_all(&staging_root)
            .map_err(|error| format!("Could not clean staging directory: {error}"))?;
    }
    let bin_dir = staging_root.join("usr/bin");
    let share_base = staging_root.join("usr/share/x265_convert_script");
    let share_src = share_base.join("src");
    let config_dir = share_src.join("config");
    let profiles_dir = share_src.join("profiles");
    let doc_dir = staging_root.join("usr/share/doc/x265_convert_script");
    let license_dir = staging_root.join("usr/share/licenses/x265-convert-script");
    let man_dir = staging_root.join("usr/share/man/man1");
    let metainfo_dir = staging_root.join("usr/share/metainfo");
    for dir in [
        &bin_dir,
        &config_dir,
        &profiles_dir,
        &doc_dir,
        &license_dir,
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
    let license_file = repo_root.join("LICENSE");
    if license_file.is_file() {
        copy_file(&license_file, &license_dir.join("LICENSE"))?;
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

    let top_dir = target_dir.join("rpmbuild");
    for dir in ["BUILD", "RPMS", "SOURCES", "SPECS", "SRPMS"] {
        fs::create_dir_all(top_dir.join(dir))
            .map_err(|error| format!("Could not create rpmbuild {dir}: {error}"))?;
    }
    let spec_path = top_dir.join("SPECS/x265-convert-script.spec");
    let rpm_release = rpm_release(&channel, &release);
    let date = changelog_date();
    let mut files = vec![
        "%attr(0755,root,root) /usr/bin/convert_x265".to_string(),
        "%attr(0755,root,root) /usr/bin/check_x265".to_string(),
        "%attr(0755,root,root) /usr/bin/status_server".to_string(),
        "/usr/share/x265_convert_script".to_string(),
        "/usr/share/doc/x265_convert_script".to_string(),
        "/usr/share/man/man1/convert_x265.1".to_string(),
        "/usr/share/metainfo/x265_converter_script.appdata.xml".to_string(),
    ];
    if license_file.is_file() {
        files.push("/usr/share/licenses/x265-convert-script/LICENSE".to_string());
    }
    let spec = format!(
        "%global debug_package %{{nil}}\n\
         %global _build_id_links none\n\
         %define __os_install_post %{{nil}}\n\
         \n\
         Name: {package_name}\n\
         Version: {version}\n\
         Release: {rpm_release}%{{?dist}}\n\
         Summary: {description}\n\
         License: {license}\n\
         URL: https://github.com/alexis900/x265_convert_script\n\
         Requires: /usr/bin/ffmpeg\n\
         AutoReqProv: no\n\
         \n\
         %description\n\
         {description}\n\
         \n\
         %install\n\
         install -d %{{buildroot}}/usr/bin %{{buildroot}}/usr/share\n\
         install -m 0755 {staging}/usr/bin/convert_x265 %{{buildroot}}/usr/bin/convert_x265\n\
         install -m 0755 {staging}/usr/bin/check_x265 %{{buildroot}}/usr/bin/check_x265\n\
         install -m 0755 {staging}/usr/bin/status_server %{{buildroot}}/usr/bin/status_server\n\
         cp -a {staging}/usr/share/. %{{buildroot}}/usr/share/\n\
         \n\
         %files\n\
         %defattr(0644,root,root,0755)\n\
         {files}\n\
         \n\
         %changelog\n\
         * {date} {maintainer} - {version}-{rpm_release}\n\
         - Initial package\n",
        files = files.join("\n"),
        staging = staging_root.display()
    );
    fs::write(&spec_path, spec)
        .map_err(|error| format!("Could not write {}: {error}", spec_path.display()))?;

    let status = Command::new("rpmbuild")
        .arg("-bb")
        .arg("--define")
        .arg(format!("_topdir {}", top_dir.display()))
        .arg(&spec_path)
        .status()
        .map_err(|error| format!("Could not run rpmbuild: {error}"))?;
    if !status.success() {
        return Err(format!(
            "rpmbuild failed with status {}",
            status.code().unwrap_or(-1)
        ));
    }

    let built = find_rpm(&top_dir.join("RPMS"))
        .ok_or_else(|| "rpmbuild succeeded but no .rpm was produced".to_string())?;
    let build_dir = target_dir.join("rpm");
    fs::create_dir_all(&build_dir)
        .map_err(|error| format!("Could not create build directory: {error}"))?;
    let file_name = built
        .file_name()
        .ok_or_else(|| "Built RPM has no file name".to_string())?;
    let rpm_path = build_dir.join(file_name);
    fs::copy(&built, &rpm_path).map_err(|error| format!("Could not copy built RPM: {error}"))?;
    println!("Package created: {}", rpm_path.display());
    Ok(())
}

fn rpm_release(channel: &str, release: &str) -> String {
    let release = release.trim();
    let release = if release.is_empty() { "1" } else { release };
    let channel = channel.trim().to_ascii_lowercase();
    if channel.is_empty() || channel == "stable" || channel == "release" {
        release.to_string()
    } else {
        format!("{release}.{channel}")
    }
}

fn changelog_date() -> String {
    Command::new("date")
        .env("LC_ALL", "C")
        .arg("+%a %b %d %Y")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Thu Jan 01 1970".to_string())
}

fn find_rpm(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_rpm(&path) {
                files.push(found);
            }
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rpm") {
            files.push(path);
        }
    }
    files.sort();
    files.pop()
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
        let entry = entry.map_err(|error| format!("Could not read file entry: {error}"))?;
        let path = entry.path();
        if path.is_file() {
            copy_file(&path, &destination.join(entry.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rpm_release_and_reads_assignments() {
        assert_eq!(rpm_release("alpha", "1"), "1.alpha");
        assert_eq!(rpm_release("stable", "2"), "2");
        assert_eq!(rpm_release("", "1"), "1");
        let text = "PACKAGE_NAME=\"demo\"\nVERSION=0.2.0\nCHANNEL=\"beta\"\n";
        assert_eq!(assignment(text, "PACKAGE_NAME").as_deref(), Some("demo"));
        assert_eq!(assignment(text, "VERSION").as_deref(), Some("0.2.0"));
        assert_eq!(assignment(text, "CHANNEL").as_deref(), Some("beta"));
        assert_eq!(assignment(text, "MISSING"), None);
    }
}
