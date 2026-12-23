//! Declarative plugin loader, overrides and lifecycle hooks.

use crate::config::{self, Config};
use crate::logging;
use crate::paths;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Loads and runs enabled plugins and their hooks.
pub struct PluginManager {
    directory: PathBuf,
    plugins: Vec<Box<dyn Plugin>>,
}

/// Public plugin metadata shown by --list-plugins.
pub struct PluginInfo {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
}

pub trait Plugin {
    fn name(&self) -> &str;
    fn description(&self) -> &str {
        ""
    }
    fn init(&mut self, _cfg: &mut Config) -> Result<(), String> {
        Ok(())
    }
    fn before_convert(&mut self, _input: &Path, _output: &Path) -> Result<(), String> {
        Ok(())
    }
    fn after_convert(
        &mut self,
        _input: &Path,
        _output: &Path,
        _success: bool,
    ) -> Result<(), String> {
        Ok(())
    }
}

struct ManifestPlugin {
    name: String,
    description: String,
    directory: PathBuf,
    overrides: BTreeMap<String, String>,
    command: Option<PathBuf>,
}

impl Plugin for ManifestPlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn init(&mut self, cfg: &mut Config) -> Result<(), String> {
        for (key, value) in &self.overrides {
            cfg.apply_plugin_override(key, value)?;
        }
        if let Some(command) = &self.command {
            let output = run_command_hook(command, &self.directory, "init", &[])?;
            let overrides = config::parse_values_text(&output, &BTreeMap::new())
                .map_err(|error| format!("plugin '{}' init output: {error}", self.name))?;
            for (key, value) in overrides {
                cfg.apply_plugin_override(&key, &value)?;
            }
        }
        Ok(())
    }

    fn before_convert(&mut self, input: &Path, output: &Path) -> Result<(), String> {
        let Some(command) = &self.command else {
            return Ok(());
        };
        let args = vec![
            OsString::from("--input"),
            input.as_os_str().to_os_string(),
            OsString::from("--output"),
            output.as_os_str().to_os_string(),
        ];
        let stdout = run_command_hook(command, &self.directory, "before-convert", &args)?;
        if !stdout.trim().is_empty() {
            logging::debug(format!(
                "Plugin '{}' before-convert: {}",
                self.name,
                stdout.trim()
            ));
        }
        Ok(())
    }

    fn after_convert(&mut self, input: &Path, output: &Path, success: bool) -> Result<(), String> {
        let Some(command) = &self.command else {
            return Ok(());
        };
        let args = vec![
            OsString::from("--input"),
            input.as_os_str().to_os_string(),
            OsString::from("--output"),
            output.as_os_str().to_os_string(),
            OsString::from("--status"),
            OsString::from(if success { "ok" } else { "failed" }),
        ];
        let stdout = run_command_hook(command, &self.directory, "after-convert", &args)?;
        if !stdout.trim().is_empty() {
            logging::debug(format!(
                "Plugin '{}' after-convert: {}",
                self.name,
                stdout.trim()
            ));
        }
        Ok(())
    }
}

impl PluginManager {
    pub fn new(share_path: &Path) -> Self {
        Self {
            directory: paths::plugins_dir(share_path),
            plugins: Vec::new(),
        }
    }

    pub fn list(&self) -> Result<Vec<PluginInfo>, String> {
        let mut result = Vec::new();
        for path in discover_manifest_paths(&self.directory)? {
            let manifest = load_manifest(&path)?;
            result.push(PluginInfo {
                name: manifest.name,
                description: manifest.description,
                path,
            });
        }
        result.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(result)
    }

    pub fn load_enabled(&mut self, names: &[String]) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for name in names {
            let name = name.trim();
            if name.is_empty() || !seen.insert(name.to_string()) {
                continue;
            }
            let plugin = self.load_named(name)?;
            logging::info(format!(
                "Loaded plugin: {}{}",
                plugin.name(),
                if plugin.description().is_empty() {
                    String::new()
                } else {
                    format!(" ({})", plugin.description())
                }
            ));
            self.plugins.push(plugin);
        }
        Ok(())
    }

    fn load_named(&self, name: &str) -> Result<Box<dyn Plugin>, String> {
        if !is_valid_plugin_name(name) {
            return Err(format!("Invalid plugin name: {name}"));
        }
        let candidates = [
            self.directory.join(format!("{name}.plugin")),
            self.directory.join(format!("{name}.conf")),
            self.directory.join(name).join("plugin.conf"),
        ];
        let Some(path) = candidates.into_iter().find(|candidate| candidate.is_file()) else {
            return Err(format!(
                "Plugin not found: {name} (searched in {})",
                self.directory.display()
            ));
        };
        let manifest = load_manifest(&path)?;
        Ok(Box::new(manifest))
    }

    pub fn init(&mut self, cfg: &mut Config) -> Result<(), String> {
        for plugin in &mut self.plugins {
            if let Err(error) = plugin.init(cfg) {
                logging::error(format!("Plugin '{}' init failed: {error}", plugin.name()));
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn before_convert(&mut self, input: &Path, output: &Path) -> Result<(), String> {
        for plugin in &mut self.plugins {
            if let Err(error) = plugin.before_convert(input, output) {
                logging::error(format!(
                    "Plugin '{}' before_convert failed: {error}",
                    plugin.name()
                ));
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn after_convert(&mut self, input: &Path, output: &Path, success: bool) {
        for plugin in &mut self.plugins {
            if let Err(error) = plugin.after_convert(input, output, success) {
                logging::warning(format!(
                    "Plugin '{}' after_convert failed: {error}",
                    plugin.name()
                ));
            }
        }
    }
}

fn discover_manifest_paths(directory: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(directory).map_err(|error| {
        format!(
            "Could not read plugins directory {}: {error}",
            directory.display()
        )
    })?;
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let is_manifest = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| matches!(extension, "plugin" | "conf"));
            if is_manifest {
                paths.push(path);
            }
        } else if path.is_dir() && path.join("plugin.conf").is_file() {
            paths.push(path.join("plugin.conf"));
        }
    }
    paths.sort();
    Ok(paths)
}

fn load_manifest(path: &Path) -> Result<ManifestPlugin, String> {
    let values = config::parse_values_file(path, &BTreeMap::new())?;
    let file_stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "plugin".to_string());
    let directory = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let mut overrides = BTreeMap::new();
    let mut name = None;
    let mut description = String::new();
    let mut command = None;

    for (key, value) in values {
        match key.as_str() {
            "name" => name = Some(value),
            "description" => description = value,
            "command" => {
                let candidate = PathBuf::from(&value);
                let resolved = if candidate.is_absolute() {
                    candidate
                } else {
                    directory.join(candidate)
                };
                command = Some(resolved);
            }
            _ => {
                overrides.insert(key, value);
            }
        }
    }

    let name = name.unwrap_or_else(|| {
        if directory.join("plugin.conf") == path {
            directory
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or(file_stem)
        } else {
            file_stem
        }
    });
    if !is_valid_plugin_name(&name) {
        return Err(format!("Invalid plugin name in {}: {name}", path.display()));
    }
    if let Some(command) = &command {
        let executable = fs::metadata(command)
            .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false);
        if !executable {
            return Err(format!(
                "Plugin '{}' command is not executable: {}",
                name,
                command.display()
            ));
        }
    }

    Ok(ManifestPlugin {
        name,
        description,
        directory,
        overrides,
        command,
    })
}

fn is_valid_plugin_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
        && !name.contains("..")
}

fn run_command_hook(
    command: &Path,
    directory: &Path,
    hook: &str,
    args: &[OsString],
) -> Result<String, String> {
    let output = Command::new(command)
        .arg(hook)
        .args(args)
        .current_dir(directory)
        .output()
        .map_err(|error| format!("could not execute {}: {error}", command.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "command failed with status {}{}",
            output.status.code().unwrap_or(-1),
            if stderr.is_empty() {
                String::new()
            } else {
                format!(": {stderr}")
            }
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "x265-plugin-{prefix}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn repo_config() -> Config {
        Config::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    struct RecordingPlugin {
        name: String,
        events: Rc<RefCell<Vec<String>>>,
    }

    impl Plugin for RecordingPlugin {
        fn name(&self) -> &str {
            &self.name
        }
        fn init(&mut self, cfg: &mut Config) -> Result<(), String> {
            cfg.apply_plugin_override("CRF", "19")?;
            self.events.borrow_mut().push("init".to_string());
            Ok(())
        }
        fn before_convert(&mut self, _input: &Path, _output: &Path) -> Result<(), String> {
            self.events.borrow_mut().push("before".to_string());
            Ok(())
        }
        fn after_convert(
            &mut self,
            _input: &Path,
            _output: &Path,
            success: bool,
        ) -> Result<(), String> {
            self.events.borrow_mut().push(format!("after:{success}"));
            Ok(())
        }
    }

    #[test]
    fn loads_manifest_and_applies_overrides() {
        let dir = temp_dir("manifest");
        fs::write(
            dir.join("nvenc.plugin"),
            "name=nvenc\ndescription=NVENC encoder\nVIDEO_CODEC=hevc_nvenc\nPRESET=p4\nCRF=23\n",
        )
        .unwrap();
        let manager_dir = dir.clone();
        let mut manager = PluginManager {
            directory: manager_dir,
            plugins: Vec::new(),
        };
        manager.load_enabled(&["nvenc".to_string()]).unwrap();
        let mut cfg = repo_config();
        manager.init(&mut cfg).unwrap();
        assert_eq!(cfg.video_codec, "hevc_nvenc");
        assert_eq!(cfg.preset, "p4");
        assert_eq!(cfg.crf, "23");
        let listed = manager.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "nvenc");
        assert!(listed[0].description.contains("NVENC"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_unknown_and_invalid_plugins() {
        let dir = temp_dir("errors");
        let mut manager = PluginManager {
            directory: dir.clone(),
            plugins: Vec::new(),
        };
        assert!(manager.load_enabled(&["missing".to_string()]).is_err());
        assert!(manager.load_enabled(&["../escape".to_string()]).is_err());
        fs::write(dir.join("empty.plugin"), "UNKNOWN_SETTING=1\n").unwrap();
        manager.load_enabled(&["empty".to_string()]).unwrap();
        let mut cfg = repo_config();
        assert!(manager.init(&mut cfg).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invokes_native_plugin_hooks() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let mut manager = PluginManager {
            directory: PathBuf::from("."),
            plugins: vec![Box::new(RecordingPlugin {
                name: "recorder".to_string(),
                events: events.clone(),
            })],
        };
        let mut cfg = repo_config();
        manager.init(&mut cfg).unwrap();
        assert_eq!(cfg.crf, "19");
        let input = Path::new("/tmp/in.mkv");
        let output = Path::new("/tmp/out.mkv");
        manager.before_convert(input, output).unwrap();
        manager.after_convert(input, output, true);
        assert_eq!(*events.borrow(), vec!["init", "before", "after:true"]);
    }
}
