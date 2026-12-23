use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use x265_convert_script::xattrs;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempHome {
    root: PathBuf,
    media: PathBuf,
    remote_version: PathBuf,
}

impl TempHome {
    fn new() -> Self {
        Self::with_debug(false)
    }

    fn with_debug(debug: bool) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "x265-cli-test-{}-{counter}-{nonce}",
            std::process::id()
        ));
        let media = root.join("media");
        fs::create_dir_all(root.join("src/config")).unwrap();
        fs::create_dir_all(root.join("src/profiles")).unwrap();
        fs::create_dir_all(&media).unwrap();

        fs::write(root.join("src/version"), "VERSION=0.1.0\nCHANNEL=alpha\n").unwrap();
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for entry in fs::read_dir(repo.join("src/profiles")).unwrap().flatten() {
            let path = entry.path();
            if path.is_file() {
                fs::copy(&path, root.join("src/profiles").join(entry.file_name())).unwrap();
            }
        }
        let remote_version = root.join("remote-version");
        fs::write(&remote_version, "VERSION=0.1.0\nCHANNEL=alpha\n").unwrap();
        let config = format!(
            "ACTUAL_DIR=\"{}\"\nLOG_FILE=\"{}/logs/main.log\"\nFFMPEG_LOG_FILE=\"{}/logs/ffmpeg.log\"\nREMAINING_LOG=\"{}/logs/remaining.log\"\nOUTPUT_EXTENSION=\"mkv\"\nDEBUG={debug}\nCHECK_LATESTS_VERSION=\"file://{}\"\nPRESET=\"ultrafast\"\nCRF=30\nVIDEO_CODEC=\"libx265\"\nAUDIO_CODEC=\"copy\"\nSUBTITLE_CODEC=\"srt\"\nFFMPEG_LOG_LEVEL=\"error\"\nBACKUP_DIR=\"${{ACTUAL_DIR}}/backup\"\nTRASH_DIR=\"${{ACTUAL_DIR}}/.trash\"\nLOG_LEVEL=\"DEBUG\"\nSLEEP_TIME=0\n",
            media.display(),
            root.display(),
            root.display(),
            root.display(),
            remote_version.display(),
        );
        fs::write(root.join("src/config/preferences.conf"), config).unwrap();
        Self {
            root,
            media,
            remote_version,
        }
    }

    fn command(&self, binary: &str) -> Command {
        let mut command = Command::new(binary);
        command.env("X265_CONVERT_HOME", &self.root);
        command
    }

    fn run_convert(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_convert_x265"))
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok()
        && Command::new("ffprobe").arg("-version").output().is_ok()
}

fn run_ffmpeg(args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg failed with args {args:?}");
}

fn codec_of(path: &Path) -> String {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn version_check_reports_available_latest_and_warning() {
    let home = TempHome::new();

    fs::write(&home.remote_version, "VERSION=9.9.9\nCHANNEL=stable\n").unwrap();
    let output = home.run_convert(&["--version"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("A new version is available: 9.9.9-stable"));
    assert!(stdout.contains("current: 0.1.0-alpha"));

    fs::write(&home.remote_version, "VERSION=0.1.0\nCHANNEL=alpha\n").unwrap();
    let output = home.run_convert(&["--version"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout)
        .contains("You are using the latest version: 0.1.0-alpha"));

    fs::remove_file(&home.remote_version).unwrap();
    let output = home.run_convert(&["--version"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Warning: Unable to check for updates")
    );
}

#[test]
fn help_and_profiles_are_available() {
    let home = TempHome::new();
    let output = home.run_convert(&["--help"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--input, -i <file|directory>"));

    let output = home.run_convert(&["--list-profiles"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("fast.conf"));
    assert!(stdout.contains("quality.conf"));

    let output = home
        .command(env!("CARGO_BIN_EXE_convert_x265"))
        .args(["--profile", "fast", "--input", "/no-such-path"])
        .output()
        .unwrap();
    assert!(!output.status.success());
}

#[test]
fn profile_debug_output_shows_overrides() {
    let home = TempHome::with_debug(true);
    let output = home.run_convert(&["--profile", "fast", "--input", "/no-such-path"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("PRESET: ultrafast"));
    assert!(stdout.contains("CRF: 24"));
    assert!(stdout.contains("AUDIO_CODEC: aac"));
}

#[test]
fn xattr_cli_checks_and_clears_markers() {
    let home = TempHome::new();
    let file = home.root.join("sample.mkv");
    fs::write(&file, b"x").unwrap();
    xattrs::mark_xattr_larger(&file).unwrap();

    let output = home.run_convert(&["--check-xattr", file.to_str().unwrap()]);
    assert!(output.status.success());

    let output = home.run_convert(&["--clear-xattr-larger", file.to_str().unwrap()]);
    assert!(output.status.success());

    let output = home.run_convert(&["--check-xattr", file.to_str().unwrap()]);
    assert!(!output.status.success());
}

#[test]
fn converts_h264_to_hevc_and_removes_original() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let input = home.media.join("sample.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        input.to_str().unwrap(),
    ]);
    let output = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Progress:"));
    let converted = home.media.join("sample.x265.mkv");
    assert!(converted.is_file());
    assert!(!input.exists());
    assert_eq!(codec_of(&converted), "hevc");
    let history = fs::read_to_string(home.root.join("logs/main.log.history")).unwrap();
    let fields: Vec<&str> = history.lines().next().unwrap().split('\t').collect();
    assert_eq!(fields.len(), 7);
    assert_eq!(
        fields[4],
        fs::metadata(&converted).unwrap().len().to_string()
    );
    assert!(fields[3].parse::<u64>().unwrap() > 0);
}

#[test]
fn converts_files_in_parallel() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let config_path = home.root.join("src/config/preferences.conf");
    let config = fs::read_to_string(&config_path)
        .unwrap()
        .replace("SLEEP_TIME=0", "SLEEP_TIME=0\nPARALLEL=2\n");
    fs::write(&config_path, config).unwrap();
    for index in 1..=2 {
        let input = home.media.join(format!("par{index}.h264.mkv"));
        run_ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=160x120:rate=10:duration=1",
            "-c:v",
            "libx264",
            "-crf",
            "10",
            "-pix_fmt",
            "yuv420p",
            input.to_str().unwrap(),
        ]);
    }
    let output = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Processing 2 files with 2 parallel workers"));
    assert_eq!(codec_of(&home.media.join("par1.x265.mkv")), "hevc");
    assert_eq!(codec_of(&home.media.join("par2.x265.mkv")), "hevc");
    let history = fs::read_to_string(home.root.join("logs/main.log.history")).unwrap();
    assert_eq!(history.lines().count(), 2);
}

#[test]
fn skips_h264_when_estimated_hevc_is_not_smaller() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let input = home.media.join("tiny.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        input.to_str().unwrap(),
    ]);
    let output = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("is not smaller than original"));
    assert!(input.is_file());
    assert!(!home.media.join("tiny.x265.mkv").exists());
    assert!(xattrs::check_xattr_larger(&input));
}

#[test]
fn x264_fallback_marks_larger_and_does_not_loop() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let input = home.media.join("tiny.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=size=64x64:rate=10:duration=1",
        "-c:v",
        "mpeg4",
        "-q:v",
        "31",
        input.to_str().unwrap(),
    ]);
    let output = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(output.status.success());
    let converted = home.media.join("tiny.x264.mkv");
    assert!(converted.is_file());
    assert!(xattrs::check_xattr_larger(&converted));

    let second = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(second.status.success());
    assert!(String::from_utf8_lossy(&second.stdout)
        .contains("No files found to convert or change container. Exiting..."));
}

#[test]
fn remuxes_hevc_into_configured_container() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let input = home.media.join("tiny.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=128x96:rate=10:duration=1",
        "-c:v",
        "libx265",
        "-preset",
        "ultrafast",
        "-x265-params",
        "log-level=error",
        "-an",
        input.to_str().unwrap(),
    ]);
    let output = home.run_convert(&["--input", home.media.to_str().unwrap()]);
    assert!(output.status.success());
    let converted = home.media.join("tiny.x265.mkv");
    assert!(converted.is_file());
    assert!(!input.exists());
    assert_eq!(codec_of(&converted), "hevc");
}

#[test]
fn plugins_list_apply_and_fail_cleanly() {
    let home = TempHome::new();
    let plugins_dir = home.root.join("plugins");
    fs::create_dir_all(&plugins_dir).unwrap();
    fs::write(
        plugins_dir.join("h264_only.plugin"),
        "name=h264_only\ndescription=Force libx264\nVIDEO_CODEC=libx264\nPRESET=ultrafast\n",
    )
    .unwrap();

    let listed = home.run_convert(&["--list-plugins"]);
    assert!(listed.status.success());
    let stdout = String::from_utf8_lossy(&listed.stdout);
    assert!(stdout.contains("h264_only - Force libx264"));

    let missing = home.run_convert(&[
        "--plugin",
        "missing_plugin",
        "--input",
        home.media.to_str().unwrap(),
    ]);
    assert!(!missing.status.success());
    let log = fs::read_to_string(home.root.join("logs/main.log")).unwrap_or_default();
    assert!(log.contains("Plugin not found: missing_plugin"));

    if !ffmpeg_available() {
        return;
    }
    let input = home.media.join("plugin-input.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        input.to_str().unwrap(),
    ]);
    let converted = home.run_convert(&[
        "--plugin",
        "h264_only",
        "--input",
        home.media.to_str().unwrap(),
    ]);
    assert!(
        converted.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&converted.stdout),
        String::from_utf8_lossy(&converted.stderr)
    );
    let output = home.media.join("plugin-input.x265.mkv");
    assert!(output.is_file());
    assert_eq!(codec_of(&output), "h264");
}

#[test]
fn check_x265_lists_pending_files() {
    if !ffmpeg_available() {
        return;
    }
    let home = TempHome::new();
    let input = home.media.join("pending.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        input.to_str().unwrap(),
    ]);
    let output = home
        .command(env!("CARGO_BIN_EXE_check_x265"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Pending file to process:"));
    let remaining = fs::read_to_string(home.root.join("logs/remaining.log")).unwrap();
    assert!(remaining.contains("Pending file to process:"));
}
