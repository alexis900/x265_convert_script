//! Minimal POSIX signal handling for clean shutdown.
//!
//! Installs handlers for SIGINT, SIGTERM and SIGHUP that only store the signal
//! number and forward termination to the active ffmpeg child. The main loop
//! checks [`triggered`] and cleans partial outputs/temporaries gracefully.

use std::sync::atomic::{AtomicI32, Ordering};

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
const SIGCONT: i32 = 18;

static RECEIVED: AtomicI32 = AtomicI32::new(0);
static CHILD_PID: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
    fn kill(pid: i32, sig: i32) -> i32;
}

extern "C" fn handle_signal(signum: i32) {
    RECEIVED.store(signum, Ordering::SeqCst);
    let pid = CHILD_PID.load(Ordering::SeqCst);
    if pid > 0 {
        // kill(2) and SIGCONT are async-signal-safe.
        unsafe {
            kill(pid, SIGCONT);
            kill(pid, SIGTERM);
        }
    }
}

/// Install handlers for SIGINT, SIGTERM and SIGHUP.
pub fn install() {
    let handler = handle_signal as *const () as usize;
    unsafe {
        signal(SIGINT, handler);
        signal(SIGTERM, handler);
        signal(SIGHUP, handler);
    }
}

/// Return the signal number received, if any.
pub fn triggered() -> Option<i32> {
    match RECEIVED.load(Ordering::SeqCst) {
        0 => None,
        value => Some(value),
    }
}

/// Clear a previously recorded signal.
pub fn reset() {
    RECEIVED.store(0, Ordering::SeqCst);
    CHILD_PID.store(0, Ordering::SeqCst);
}

/// Register the currently running ffmpeg child so signals can stop it.
pub fn set_child(pid: u32) {
    CHILD_PID.store(pid as i32, Ordering::SeqCst);
}

/// Forget the registered child process.
pub fn clear_child() {
    CHILD_PID.store(0, Ordering::SeqCst);
}

/// Exit code compatible with shell convention (128 + signal).
pub fn exit_code(signal: i32) -> u8 {
    (128 + signal).clamp(1, 255) as u8
}

/// Human-readable termination message.
pub fn message(signal: i32) -> String {
    format!("Interrupted by signal {signal}; cleaning up partial files.")
}

/// Send SIGSTOP/SIGCONT/SIGTERM to a process (used by CPU throttling and tests).
pub fn send_signal(pid: u32, signal_number: i32) -> bool {
    unsafe { kill(pid as i32, signal_number) == 0 }
}

/// SIGSTOP constant for CPU throttling.
pub const STOP: i32 = 19;
/// SIGCONT constant for CPU throttling.
pub const CONT: i32 = SIGCONT;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_exit_codes_and_messages() {
        assert_eq!(exit_code(SIGINT), 130);
        assert_eq!(exit_code(SIGTERM), 143);
        assert!(message(SIGTERM).contains("143") || message(SIGTERM).contains("15"));
        reset();
        assert_eq!(triggered(), None);
    }
}
