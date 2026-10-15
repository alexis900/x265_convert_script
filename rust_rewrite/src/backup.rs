use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::info;

pub fn backup_path_for_file(file: &Path, backup_dir: &str) -> PathBuf {
    let safe_name = file.to_string_lossy().replace("/", "__");
    let safe_name = safe_name.trim_start_matches("__");
    PathBuf::from(backup_dir).join(format!("{}.bak", safe_name))
}

pub fn create_backup(file: &Path, backup_dir: &str) -> Result<PathBuf> {
    let backup_path = backup_path_for_file(file, backup_dir);
    fs::create_dir_all(backup_dir)?;
    fs::copy(file, &backup_path)?;
    info!("Backup created for: {:?}", file);
    Ok(backup_path)
}

pub fn delete_backup(file: &Path, backup_dir: &str) -> Result<()> {
    let backup_path = backup_path_for_file(file, backup_dir);
    if backup_path.exists() {
        fs::remove_file(backup_path)?;
        info!("Backup deleted for: {:?}", file);
    }
    Ok(())
}

pub fn restore_backup(file: &Path, backup_dir: &str) -> Result<()> {
    let backup_path = backup_path_for_file(file, backup_dir);
    if backup_path.exists() {
        fs::copy(&backup_path, file)?;
        info!("Restored backup for: {:?}", file);
    } else {
        anyhow::bail!("Backup file not found at {:?}", backup_path);
    }
    Ok(())
}
