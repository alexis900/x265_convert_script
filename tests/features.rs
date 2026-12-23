use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use x265_convert_script::{sha256, signals, xattrs};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Home {
    root: PathBuf,
    media: PathBuf,
    remote_version: PathBuf,
}

impl Home {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "x265-features-{}-{counter}-{nonce}",
            std::process::id()
        ));
        let media = root.join("media");
        fs::create_dir_all(root.join("src/config")).unwrap();
        fs::create_dir_all(root.join("src/profiles")).unwrap();
        fs::create_dir_all(&media).unwrap();
        fs::write(root.join("src/version"), "VERSION=0.1.0\nCHANNEL=alpha\n").unwrap();
        let remote_version = root.join("remote-version");
        fs::write(&remote_version, "VERSION=0.1.0\nCHANNEL=alpha\n").unwrap();
        let config = format!(
            "ACTUAL_DIR=\"{}\"\nLOG_FILE=\"{}/logs/main.log\"\nFFMPEG_LOG_FILE=\"{}/logs/ffmpeg.log\"\nREMAINING_LOG=\"{}/logs/remaining.log\"\nOUTPUT_EXTENSION=\"mkv\"\nDEBUG=false\nCHECK_LATESTS_VERSION=\"file://{}\"\nPRESET=\"ultrafast\"\nCRF=30\nVIDEO_CODEC=\"libx265\"\nAUDIO_CODEC=\"copy\"\nSUBTITLE_CODEC=\"srt\"\nFFMPEG_LOG_LEVEL=\"error\"\nBACKUP_DIR=\"${{ACTUAL_DIR}}/backup\"\nLOG_LEVEL=\"DEBUG\"\nSLEEP_TIME=0\nMIN_FREE_SPACE_MB=1\nTRASH_DIR=\"{}/trash\"\n",
            media.display(),
            root.display(),
            root.display(),
            root.display(),
            remote_version.display(),
            root.display(),
        );
        fs::write(root.join("src/config/preferences.conf"), config).unwrap();
        Self {
            root,
            media,
            remote_version,
        }
    }

    fn append_config(&self, extra: &str) {
        let path = self.root.join("src/config/preferences.conf");
        let mut config = fs::read_to_string(&path).unwrap();
        config.push_str(extra);
        fs::write(path, config).unwrap();
    }

    fn command(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_convert_x265"))
            .env("X265_CONVERT_HOME", &self.root)
            .args(args)
            .output()
            .unwrap()
    }

    fn convert(&self, args: &[&str]) -> Output {
        self.command(args)
    }
}

impl Drop for Home {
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

fn make_video(path: &Path, duration: f32) {
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &format!("testsrc=size=160x120:rate=10:duration={duration}"),
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        path.to_str().unwrap(),
    ]);
}

fn assert_ok(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn output_directory_preserves_relative_subdirectories() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let season = home.media.join("Season 1");
    fs::create_dir_all(&season).unwrap();
    make_video(&season.join("episode.h264.mkv"), 1.0);
    let out = home.root.join("converted");
    let output = home.convert(&[
        "--input",
        home.media.to_str().unwrap(),
        "--output",
        out.to_str().unwrap(),
    ]);
    assert_ok(&output);
    assert!(out.join("Season 1/episode.x265.mkv").is_file());
    assert!(!season.join("episode.h264.mkv").exists());
    assert!(!season.join("episode.x265.mkv").exists());
}

#[test]
fn import_filters_by_extension_size_and_age() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let mkv = home.media.join("a.h264.mkv");
    let mp4 = home.media.join("b.h264.mp4");
    make_video(&mkv, 1.0);
    make_video(&mp4, 1.0);
    let output = home.convert(&["--input", home.media.to_str().unwrap(), "--ext", "mkv"]);
    assert_ok(&output);
    assert!(home.media.join("a.x265.mkv").is_file());
    assert!(mp4.is_file());
    assert!(!home.media.join("b.x265.mkv").exists());

    let tiny = home.media.join("tiny.h264.mkv");
    make_video(&tiny, 1.0);
    let output = home.convert(&[
        "--input",
        home.media.to_str().unwrap(),
        "--ext",
        "mkv",
        "--min-size",
        "1GB",
    ]);
    assert_ok(&output);
    assert!(tiny.is_file());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("Processing file:"));

    let old = home.media.join("old.h264.mkv");
    make_video(&old, 1.0);
    let file = fs::OpenOptions::new().write(true).open(&old).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(7200))
        .unwrap();
    let output = home.convert(&[
        "--input",
        home.media.to_str().unwrap(),
        "--ext",
        "mkv",
        "--max-age",
        "1h",
    ]);
    assert_ok(&output);
    assert!(old.is_file());
}

#[test]
fn adaptive_quality_uses_cli_auto_values() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let input = home.media.join("adaptive.h264.mkv");
    make_video(&input, 1.0);
    let output = home.convert(&[
        "--input",
        input.to_str().unwrap(),
        "--preset",
        "auto",
        "--crf",
        "auto",
    ]);
    assert_ok(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Adaptive quality"));
    assert!(home.media.join("adaptive.x265.mkv").is_file());
}

#[test]
fn signal_interrupt_cleans_partial_output_and_keeps_original() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let input = home.media.join("long.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=640x480:rate=25:duration=12",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        input.to_str().unwrap(),
    ]);
    let child = Command::new(env!("CARGO_BIN_EXE_convert_x265"))
        .env("X265_CONVERT_HOME", &home.root)
        .args(["--input", input.to_str().unwrap()])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let child_pid = child.id();
    std::thread::sleep(Duration::from_millis(250));
    assert!(signals::send_signal(child_pid, 15));
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(143));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Interrupted by signal"), "stderr: {stderr}");
    assert!(input.is_file());
    assert!(!home.media.join("long.x265.mkv").exists());
    assert!(!xattrs::check_xattr_skip(&input));
    let prefix = format!("x265_estimate.{child_pid}.");
    let leftovers: Vec<_> = fs::read_dir("/tmp")
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp dirs: {leftovers:?}");
}

#[test]
fn subtitle_language_filter_keeps_selected_track() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    home.append_config("SUBTITLE_INCLUDE_LANGS=\"eng\"\n");
    let eng = home.root.join("eng.srt");
    let spa = home.root.join("spa.srt");
    let body = "1\n00:00:00,000 --> 00:00:00,500\nHello\n";
    fs::write(&eng, body).unwrap();
    fs::write(&spa, body).unwrap();
    let input = home.media.join("subs.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-i",
        eng.to_str().unwrap(),
        "-i",
        spa.to_str().unwrap(),
        "-map",
        "0:v",
        "-map",
        "1:0",
        "-map",
        "2:0",
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        "-c:s",
        "srt",
        "-metadata:s:s:0",
        "language=eng",
        "-metadata:s:s:1",
        "language=spa",
        input.to_str().unwrap(),
    ]);
    let output = home.convert(&["--input", input.to_str().unwrap()]);
    assert_ok(&output);
    let converted = home.media.join("subs.x265.mkv");
    assert!(converted.is_file());
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "s",
            "-show_entries",
            "stream_tags=language",
            "-of",
            "csv=p=0",
        ])
        .arg(&converted)
        .output()
        .unwrap();
    let languages = String::from_utf8_lossy(&probe.stdout);
    let lines: Vec<&str> = languages
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(lines, vec!["eng"]);
}

#[test]
fn preserves_all_audio_subtitles_and_attachments() {
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let eng = home.root.join("eng.srt");
    let spa = home.root.join("spa.srt");
    let attachment = home.root.join("font.txt");
    let body = "1\n00:00:00,000 --> 00:00:00,500\nHello\n";
    fs::write(&eng, body).unwrap();
    fs::write(&spa, body).unwrap();
    fs::write(&attachment, "font-data").unwrap();
    let input = home.media.join("multi.h264.mkv");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=size=160x120:rate=10:duration=1",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=1",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=880:duration=1",
        "-i",
        eng.to_str().unwrap(),
        "-i",
        spa.to_str().unwrap(),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-map",
        "2:a:0",
        "-map",
        "3:0",
        "-map",
        "4:0",
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-c:s",
        "srt",
        "-metadata:s:a:0",
        "language=eng",
        "-metadata:s:a:1",
        "language=spa",
        "-metadata:s:s:0",
        "language=eng",
        "-metadata:s:s:1",
        "language=spa",
        "-attach",
        attachment.to_str().unwrap(),
        "-metadata:s:t",
        "mimetype=text/plain",
        input.to_str().unwrap(),
    ]);
    let output = home.convert(&["--input", input.to_str().unwrap()]);
    assert_ok(&output);
    let converted = home.media.join("multi.x265.mkv");
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(&converted)
        .output()
        .unwrap();
    let types: Vec<String> = String::from_utf8_lossy(&probe.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect();
    assert_eq!(types.iter().filter(|t| *t == "video").count(), 1);
    assert_eq!(types.iter().filter(|t| *t == "audio").count(), 2);
    assert_eq!(types.iter().filter(|t| *t == "subtitle").count(), 2);
    assert_eq!(types.iter().filter(|t| *t == "attachment").count(), 1);
}

#[test]
fn completion_notification_is_posted_to_webhook() {
    if !ffmpeg_available() || Command::new("curl").arg("--version").output().is_err() {
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let (sender, receiver) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while std::time::Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(2)))
                        .unwrap();
                    let mut buffer = [0u8; 4096];
                    let read = stream.read(&mut buffer).unwrap_or(0);
                    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                    let _ = sender.send(request);
                    return;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return,
            }
        }
        let _ = sender.send(String::new());
    });
    let home = Home::new();
    home.append_config(&format!(
        "NOTIFY_URL=\"http://{address}/hook\"\nNOTIFY_ON_COMPLETION=\"true\"\n"
    ));
    let input = home.media.join("notify.h264.mkv");
    make_video(&input, 1.0);
    let output = home.convert(&["--input", input.to_str().unwrap()]);
    assert_ok(&output);
    let request = receiver.recv_timeout(Duration::from_secs(9)).unwrap();
    server.join().unwrap();
    assert!(
        request.contains("X265 conversion finished"),
        "request: {request}"
    );
    assert!(request.contains("notify.h264.mkv"), "request: {request}");
}

#[test]
fn help_flags_show_usage_and_examples() {
    let home = Home::new();
    let check = Command::new(env!("CARGO_BIN_EXE_check_x265"))
        .env("X265_CONVERT_HOME", &home.root)
        .arg("--help")
        .output()
        .unwrap();
    assert!(check.status.success());
    let check_stdout = String::from_utf8_lossy(&check.stdout);
    assert!(check_stdout.contains("Usage:"));
    assert!(check_stdout.contains("Examples:"));
    assert!(check_stdout.contains("--input"));

    let server = Command::new(env!("CARGO_BIN_EXE_status_server"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(server.status.success());
    let server_stdout = String::from_utf8_lossy(&server.stdout);
    assert!(server_stdout.contains("Usage: status_server"));
    assert!(server_stdout.contains("Examples:"));
    assert!(server_stdout.contains("--watch-dir"));

    let package = Command::new(env!("CARGO_BIN_EXE_package_deb"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(package.status.success());
    assert!(String::from_utf8_lossy(&package.stdout).contains("Usage: package_deb"));
}

#[test]
fn auto_update_installs_verified_binary_and_rolls_back() {
    let home = Home::new();
    let bin_dir = home.root.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let executable = bin_dir.join("convert_x265");
    let original = fs::read(env!("CARGO_BIN_EXE_convert_x265")).unwrap();
    fs::write(&executable, &original).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    let mut updated = original.clone();
    updated.extend_from_slice(b"\0update");
    let new_binary = home.root.join("new_binary");
    fs::write(&new_binary, &updated).unwrap();
    let checksum = sha256::hex(&updated);
    fs::write(
        &home.remote_version,
        format!(
            "VERSION=9.9.9\nCHANNEL=stable\nUPDATE_URL=\"file://{}\"\nUPDATE_SHA256={}\n",
            new_binary.display(),
            checksum
        ),
    )
    .unwrap();
    let output = Command::new(&executable)
        .env("X265_CONVERT_HOME", &home.root)
        .arg("--auto-update")
        .output()
        .unwrap();
    assert_ok(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Updated to 9.9.9-stable"),
        "stdout: {stdout}"
    );
    assert_eq!(fs::read(&executable).unwrap(), updated);
    assert_eq!(
        fs::read(format!("{}.old", executable.display())).unwrap(),
        original
    );
    let rollback = Command::new(&executable)
        .env("X265_CONVERT_HOME", &home.root)
        .arg("--rollback-update")
        .output()
        .unwrap();
    assert_ok(&rollback);
    assert_eq!(fs::read(&executable).unwrap(), original);
}
