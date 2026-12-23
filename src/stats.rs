//! Aggregated history statistics, savings by title and system metrics.

use crate::history;
use crate::history::json_escape;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Default, Clone, PartialEq)]
/// Aggregated conversion counts, sizes, durations and savings.
pub struct HistorySummary {
    pub ok: u64,
    pub container: u64,
    pub container_bytes: u64,
    pub failed: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub saved_bytes: u64,
    pub saved_percent: f64,
    pub total_elapsed_secs: u64,
    pub avg_elapsed_secs: u64,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
/// GPU utilization, memory, temperature and fan metrics.
pub struct GpuMetrics {
    pub util_percent: f64,
    pub memory_used_mb: f64,
    pub memory_total_mb: f64,
    pub temperature_c: f64,
    pub fan_percent: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
/// Per-title conversion and savings summary.
pub struct TitleSummary {
    pub title: String,
    pub ok: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub saved_bytes: u64,
    pub saved_percent: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
/// Filesystem usage metrics for a path.
pub struct DiskMetrics {
    pub path: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_percent: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
/// CPU usage, load average and core count.
pub struct CpuMetrics {
    pub load1: f64,
    pub cores: usize,
    pub percent: f64,
}

/// A conversion counts in statistics only if it succeeded and produced output.
/// Container-only remuxes ("container") and failed/zero-output entries are excluded.
fn counts_in_stats(entry: &history::HistoryEntry) -> bool {
    entry.status == "ok" && entry.output_size > 0
}

/// Aggregate history entries into overall totals and savings.
pub fn summarize(entries: &[history::HistoryEntry]) -> HistorySummary {
    let mut summary = HistorySummary::default();
    for entry in entries {
        if counts_in_stats(entry) {
            summary.ok += 1;
            summary.input_bytes = summary.input_bytes.saturating_add(entry.input_size);
            summary.output_bytes = summary.output_bytes.saturating_add(entry.output_size);
            summary.total_elapsed_secs = summary
                .total_elapsed_secs
                .saturating_add(entry.elapsed_secs);
        } else if entry.status == "container" {
            summary.container += 1;
            summary.container_bytes = summary.container_bytes.saturating_add(entry.output_size);
        } else if entry.status == "failed" {
            summary.failed += 1;
        }
    }
    summary.saved_bytes = summary.input_bytes.saturating_sub(summary.output_bytes);
    if summary.input_bytes > 0 {
        summary.saved_percent = summary.saved_bytes as f64 / summary.input_bytes as f64 * 100.0;
    }
    summary.avg_elapsed_secs = summary
        .total_elapsed_secs
        .checked_div(summary.ok)
        .unwrap_or(0);
    summary
}

/// Group successful conversions and savings by series/movie title.
pub fn summarize_by_title(entries: &[history::HistoryEntry]) -> Vec<TitleSummary> {
    let mut grouped: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| counts_in_stats(entry)) {
        let (title, _) = history::display_title_for_path(&entry.input);
        if title.is_empty() {
            continue;
        }
        let totals = grouped.entry(title).or_default();
        totals.0 += 1;
        totals.1 = totals.1.saturating_add(entry.input_size);
        totals.2 = totals.2.saturating_add(entry.output_size);
    }
    let mut items: Vec<TitleSummary> = grouped
        .into_iter()
        .map(|(title, (ok, input_bytes, output_bytes))| {
            let saved_bytes = input_bytes.saturating_sub(output_bytes);
            let saved_percent = if input_bytes > 0 {
                saved_bytes as f64 / input_bytes as f64 * 100.0
            } else {
                0.0
            };
            TitleSummary {
                title,
                ok,
                input_bytes,
                output_bytes,
                saved_bytes,
                saved_percent,
            }
        })
        .collect();
    items.sort_by(|left, right| {
        right
            .saved_bytes
            .cmp(&left.saved_bytes)
            .then_with(|| left.title.cmp(&right.title))
    });
    items
}

/// Compute cumulative net savings points ordered over time.
pub fn cumulative_savings(entries: &[history::HistoryEntry]) -> Vec<(u64, u64)> {
    let mut successful: Vec<&history::HistoryEntry> = entries
        .iter()
        .filter(|entry| counts_in_stats(entry))
        .collect();
    successful.sort_by_key(|entry| entry.timestamp);
    let mut cumulative: i128 = 0;
    let mut points = Vec::with_capacity(successful.len());
    for entry in successful {
        cumulative += entry.input_size as i128 - entry.output_size as i128;
        if cumulative < 0 {
            cumulative = 0;
        }
        points.push((entry.timestamp, cumulative as u64));
    }
    points
}

/// Read disk usage for a path via df.
pub fn disk_metrics(path: &Path) -> Option<DiskMetrics> {
    let output = Command::new("df")
        .args(["-B1", "--output=size,avail"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_df_output(&text, &path.to_string_lossy())
}

/// Parse POSIX df output into disk metrics.
pub fn parse_df_output(text: &str, path: &str) -> Option<DiskMetrics> {
    let line = text.lines().nth(1)?;
    let mut values = line.split_whitespace();
    let total_bytes = values.next()?.parse::<u64>().ok()?;
    let free_bytes = values.next()?.parse::<u64>().ok()?;
    if total_bytes == 0 {
        return None;
    }
    let used = total_bytes.saturating_sub(free_bytes);
    Some(DiskMetrics {
        path: path.to_string(),
        total_bytes,
        free_bytes,
        used_percent: used as f64 / total_bytes as f64 * 100.0,
    })
}

/// Build the JSON payload served by /stats.
pub fn build_stats_json(status_file: &Path) -> String {
    let history_path = history::history_path_from_progress(status_file);
    let entries = history::load(&history_path);
    let summary = summarize(&entries);
    let by_title = summarize_by_title(&entries);
    let cumulative = cumulative_savings(&entries);
    let gpu = gpu_metrics().unwrap_or_default();
    let cpu = cpu_metrics();
    let disk_path = std::env::var("X265_DISK_PATH").unwrap_or_else(|_| "/mnt/4TB".to_string());
    let disk = disk_metrics(Path::new(&disk_path)).unwrap_or_else(|| DiskMetrics {
        path: disk_path.clone(),
        ..DiskMetrics::default()
    });

    let titles_json: Vec<String> = by_title
        .iter()
        .map(|item| {
            format!(
                "{{\"title\":\"{}\",\"ok\":{},\"input_bytes\":{},\"output_bytes\":{},\"saved_bytes\":{},\"saved_percent\":{:.1}}}",
                json_escape(&item.title),
                item.ok,
                item.input_bytes,
                item.output_bytes,
                item.saved_bytes,
                item.saved_percent
            )
        })
        .collect();
    let cumulative_json: Vec<String> = cumulative
        .iter()
        .map(|(timestamp, total)| format!("[{timestamp},{total}]"))
        .collect();

    format!(
        "{{\"ok\":{ok},\"container\":{container},\"container_bytes\":{container_bytes},\"failed\":{failed},\"input_bytes\":{input},\"output_bytes\":{output},\"saved_bytes\":{saved},\"saved_percent\":{saved_pct:.1},\"total_elapsed_secs\":{total_time},\"avg_elapsed_secs\":{avg_time},\"gpu\":{{\"util_percent\":{gpu_util:.1},\"memory_used_mb\":{gpu_used:.0},\"memory_total_mb\":{gpu_total:.0},\"temperature_c\":{gpu_temp:.0},\"fan_percent\":{gpu_fan:.0}}},\"cpu\":{{\"load1\":{load:.2},\"cores\":{cores},\"percent\":{cpu_pct:.1}}},\"disk\":{{\"path\":\"{disk_path}\",\"total_bytes\":{disk_total},\"free_bytes\":{disk_free},\"used_percent\":{disk_used:.1}}},\"by_title\":[{titles}],\"cumulative_saved\":[{cumulative}]}}",
        ok = summary.ok,
        container = summary.container,
        container_bytes = summary.container_bytes,
        failed = summary.failed,
        input = summary.input_bytes,
        output = summary.output_bytes,
        saved = summary.saved_bytes,
        saved_pct = summary.saved_percent,
        total_time = summary.total_elapsed_secs,
        avg_time = summary.avg_elapsed_secs,
        gpu_util = gpu.util_percent,
        gpu_used = gpu.memory_used_mb,
        gpu_total = gpu.memory_total_mb,
        gpu_temp = gpu.temperature_c,
        gpu_fan = gpu.fan_percent,
        load = cpu.load1,
        cores = cpu.cores,
        cpu_pct = cpu.percent,
        disk_path = json_escape(&disk.path),
        disk_total = disk.total_bytes,
        disk_free = disk.free_bytes,
        disk_used = disk.used_percent,
        titles = titles_json.join(","),
        cumulative = cumulative_json.join(","),
    )
}

/// Parse /proc/loadavg into 1/5/15 minute loads.
pub fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse::<f64>().ok()
}

/// Parse nvidia-smi output line into GPU metrics.
pub fn parse_gpu_line(line: &str) -> Option<GpuMetrics> {
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    if fields.len() < 4 {
        return None;
    }
    let util_percent = fields[0].parse::<f64>().ok()?;
    let memory_used_mb = fields[1].parse::<f64>().ok()?;
    let memory_total_mb = fields[2].parse::<f64>().ok()?;
    let temperature_c = fields[3].parse::<f64>().ok()?;
    let fan_percent = fields
        .get(4)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0);
    Some(GpuMetrics {
        util_percent,
        memory_used_mb,
        memory_total_mb,
        temperature_c,
        fan_percent,
    })
}

fn cpu_metrics() -> CpuMetrics {
    let cores = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);
    let load1 = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| parse_loadavg(&text))
        .unwrap_or(0.0);
    let percent = (load1 / cores as f64 * 100.0).clamp(0.0, 100.0);
    CpuMetrics {
        load1,
        cores,
        percent,
    }
}

fn gpu_metrics() -> Option<GpuMetrics> {
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu,fan.speed",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_gpu_line(text.lines().next()?)
}

#[allow(dead_code)]
/// Sanitize a string for use in the status JSON log field.
pub fn escape_for_log(value: &str) -> String {
    json_escape(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(status: &str, input: u64, output: u64, elapsed: u64) -> history::HistoryEntry {
        history::HistoryEntry {
            timestamp: 0,
            status: status.to_string(),
            elapsed_secs: elapsed,
            input_size: input,
            output_size: output,
            input: String::new(),
            output: String::new(),
        }
    }

    #[test]
    fn summarizes_history() {
        let summary = summarize(&[
            entry("ok", 1000, 400, 10),
            entry("ok", 500, 250, 20),
            entry("failed", 300, 0, 5),
        ]);
        assert_eq!(summary.ok, 2);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.input_bytes, 1500);
        assert_eq!(summary.output_bytes, 650);
        assert_eq!(summary.saved_bytes, 850);
        assert_eq!(summary.avg_elapsed_secs, 15);
        assert!((summary.saved_percent - 56.666).abs() < 0.1);
    }

    #[test]
    fn excludes_container_and_zero_output_entries_from_stats() {
        let entries = vec![
            entry("ok", 1000, 400, 10),
            entry("container", 2000, 2000, 2),
            entry("ok", 5000, 0, 1),
            entry("failed", 300, 0, 5),
        ];
        let summary = summarize(&entries);
        assert_eq!(summary.ok, 1);
        assert_eq!(summary.container, 1);
        assert_eq!(summary.container_bytes, 2000);
        assert_eq!(summary.failed, 1);
        assert_eq!(summary.input_bytes, 1000);
        assert_eq!(summary.output_bytes, 400);
        assert_eq!(summary.saved_bytes, 600);
        assert!(summary.saved_percent < 100.0);
    }

    #[test]
    fn parses_system_metrics() {
        assert_eq!(parse_loadavg("1.25 0.80 0.60 1/100 1234"), Some(1.25));
        let gpu = parse_gpu_line("13, 910, 4096, 45, 30").unwrap();
        assert_eq!(gpu.util_percent, 13.0);
        assert_eq!(gpu.memory_total_mb, 4096.0);
        assert_eq!(gpu.temperature_c, 45.0);
        assert_eq!(gpu.fan_percent, 30.0);
        let disk = parse_df_output("bloques de 1B Disp\n1000 250\n", "/mnt/4TB").unwrap();
        assert_eq!(disk.total_bytes, 1000);
        assert_eq!(disk.free_bytes, 250);
        assert_eq!(disk.used_percent, 75.0);
    }

    #[test]
    fn groups_savings_by_title_and_accumulates() {
        let entries = vec![
            history::HistoryEntry {
                timestamp: 2,
                status: "ok".to_string(),
                elapsed_secs: 1,
                input_size: 100,
                output_size: 60,
                input: "/mnt/4TB/Multimedia/Series/Futurama (1999)/Temporada 10/10x01.AVC.mkv"
                    .to_string(),
                output: String::new(),
            },
            history::HistoryEntry {
                timestamp: 1,
                status: "ok".to_string(),
                elapsed_secs: 1,
                input_size: 200,
                output_size: 150,
                input: "/mnt/4TB/Multimedia/Series/Futurama (1999)/Temporada 10/10x02.AVC.mkv"
                    .to_string(),
                output: String::new(),
            },
            history::HistoryEntry {
                timestamp: 3,
                status: "ok".to_string(),
                elapsed_secs: 1,
                input_size: 500,
                output_size: 200,
                input: "/mnt/4TB/Multimedia/Peliculas/Red (2022)/Red (2022).h264.mkv".to_string(),
                output: String::new(),
            },
        ];
        let grouped = summarize_by_title(&entries);
        assert_eq!(grouped[0].title, "Red (2022)");
        assert_eq!(grouped[0].saved_bytes, 300);
        assert_eq!(grouped[1].title, "Futurama");
        assert_eq!(grouped[1].ok, 2);
        assert_eq!(grouped[1].saved_bytes, 90);
        let cumulative = cumulative_savings(&entries);
        assert_eq!(cumulative, vec![(1, 50), (2, 90), (3, 390)]);
    }
}
