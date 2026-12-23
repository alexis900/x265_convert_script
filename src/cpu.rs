//! CPU usage sampling and optional ffmpeg throttling.
//!
//! Uses `/proc/stat` directly (Linux) with no external tools. When
//! `MAX_CPU_PERCENT`/`--max-cpu` is enabled, a monitor thread pauses ffmpeg with
//! SIGSTOP while CPU usage exceeds the threshold and resumes it with SIGCONT.

use crate::signals;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuSample {
    total: u64,
    idle: u64,
}

fn read_sample() -> Option<CpuSample> {
    let contents = fs::read_to_string("/proc/stat").ok()?;
    let line = contents.lines().next()?;
    let mut numbers = line
        .split_whitespace()
        .skip(1)
        .filter_map(|part| part.parse::<u64>().ok());
    let user = numbers.next()?;
    let nice = numbers.next().unwrap_or(0);
    let system = numbers.next().unwrap_or(0);
    let idle = numbers.next().unwrap_or(0);
    let iowait = numbers.next().unwrap_or(0);
    let irq = numbers.next().unwrap_or(0);
    let softirq = numbers.next().unwrap_or(0);
    let steal = numbers.next().unwrap_or(0);
    Some(CpuSample {
        total: user + nice + system + idle + iowait + irq + softirq + steal,
        idle: idle + iowait,
    })
}

/// Calculate CPU usage percentage between two samples.
pub fn usage_between(previous: (u64, u64), current: (u64, u64)) -> f64 {
    let total_delta = current.0.saturating_sub(previous.0);
    if total_delta == 0 {
        return 0.0;
    }
    let idle_delta = current.1.saturating_sub(previous.1);
    let busy = total_delta.saturating_sub(idle_delta);
    busy as f64 * 100.0 / total_delta as f64
}

/// Sample aggregate CPU usage over `window`.
pub fn current_usage(window: Duration) -> f64 {
    let first = read_sample();
    thread::sleep(window);
    let second = read_sample();
    match (first, second) {
        (Some(a), Some(b)) => usage_between((a.total, a.idle), (b.total, b.idle)),
        _ => 0.0,
    }
}

/// Block until CPU usage is at or below `max_percent`, if throttling is enabled.
pub fn wait_if_overloaded(max_percent: u8) {
    if max_percent == 0 {
        return;
    }
    loop {
        if signals::triggered().is_some() {
            return;
        }
        if current_usage(Duration::from_millis(400)) <= f64::from(max_percent) {
            return;
        }
        thread::sleep(Duration::from_millis(600));
    }
}

/// Guard that stops a background throttling monitor when dropped.
pub struct CpuMonitor {
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    pub pauses: Arc<AtomicBool>,
}

impl CpuMonitor {
    /// Start monitoring `pid` if `max_percent` is greater than zero.
    pub fn start(pid: u32, max_percent: u8) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let pauses = paused.clone();
        if max_percent == 0 {
            return Self {
                stop,
                handle: None,
                pauses,
            };
        }
        let thread_stop = stop.clone();
        let thread_paused = paused.clone();
        let handle = thread::spawn(move || {
            let mut previous = read_sample().map(|s| (s.total, s.idle));
            let mut stopped = false;
            while !thread_stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(500));
                if signals::triggered().is_some() {
                    if stopped {
                        signals::send_signal(pid, signals::CONT);
                    }
                    break;
                }
                let Some(sample) = read_sample() else {
                    continue;
                };
                let current = (sample.total, sample.idle);
                let usage = previous
                    .map(|prev| usage_between(prev, current))
                    .unwrap_or(0.0);
                previous = Some(current);
                if usage > f64::from(max_percent) {
                    if !stopped {
                        stopped = signals::send_signal(pid, signals::STOP);
                        if stopped {
                            thread_paused.store(true, Ordering::Relaxed);
                        }
                    }
                } else if stopped {
                    stopped = !signals::send_signal(pid, signals::CONT);
                    thread_paused.store(false, Ordering::Relaxed);
                }
            }
        });
        Self {
            stop,
            handle: Some(handle),
            pauses,
        }
    }

    /// True if the monitor currently has ffmpeg paused.
    pub fn is_paused(&self) -> bool {
        self.pauses.load(Ordering::Relaxed)
    }
}

impl Drop for CpuMonitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_usage_between_samples() {
        assert_eq!(usage_between((100, 40), (200, 90)), 50.0);
        assert_eq!(usage_between((100, 40), (100, 40)), 0.0);
        assert_eq!(usage_between((100, 40), (200, 140)), 0.0);
    }

    #[test]
    fn reads_cpu_usage() {
        let usage = current_usage(Duration::from_millis(20));
        assert!((0.0..=100.0).contains(&usage));
    }

    #[test]
    fn disabled_monitor_is_noop() {
        let monitor = CpuMonitor::start(0, 0);
        assert!(!monitor.is_paused());
        wait_if_overloaded(0);
    }
}
