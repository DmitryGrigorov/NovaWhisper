//! One running app, one gateway.
//!
//! Starting the app again replaces the running one: the old instance stops
//! its gateway, starts the new executable and quits. The newest start (for
//! example a freshly installed version) is the one that stays.
//!
//! The single-instance plugin always ends the *second* process, so the old
//! instance starts a third one with `WHISPR_REPLACES_PID` set; that process
//! waits for the old one to be gone before it claims the single-instance lock.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::gateway;

const REPLACES_PID: &str = "WHISPR_REPLACES_PID";
const HANDOVER_TIMEOUT: Duration = Duration::from_secs(15);

static HANDING_OVER: AtomicBool = AtomicBool::new(false);

/// Runs in the old instance when the app is started again.
pub fn replaced_by(app: &AppHandle, args: &[String], cwd: &str) {
    // Several quick starts: hand over once.
    if HANDING_OVER.swap(true, Ordering::SeqCst) {
        return;
    }
    tracing::info!("started again; handing over to the new instance");
    gateway::shutdown(app);
    let exe = started_executable(args, cwd).or_else(|| std::env::current_exe().ok());
    if let Some(exe) = exe {
        let spawned = Command::new(&exe)
            .args(args.iter().skip(1))
            .current_dir(cwd)
            .env(REPLACES_PID, std::process::id().to_string())
            .spawn();
        if let Err(e) = spawned {
            tracing::warn!("could not start {}: {e}", exe.display());
        }
    }
    app.exit(0);
}

/// Call first thing in `main`: when this process replaces an older instance,
/// wait until that one has quit.
pub fn wait_for_replaced_instance() {
    let Some(pid) = std::env::var(REPLACES_PID)
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
    else {
        return;
    };
    // Not for our own children (the gateway reads its environment as is).
    std::env::remove_var(REPLACES_PID);
    let started = Instant::now();
    while process_alive(pid) && started.elapsed() < HANDOVER_TIMEOUT {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The executable of the start that triggered the handover.
fn started_executable(args: &[String], cwd: &str) -> Option<PathBuf> {
    let first = Path::new(args.first()?);
    let path = if first.is_absolute() {
        first.to_path_buf()
    } else {
        Path::new(cwd).join(first)
    };
    path.is_file().then_some(path)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        // One CSV row per process: "name","pid",…
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")),
        Err(_) => false,
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_running_and_finished_processes() {
        assert!(process_alive(std::process::id()));

        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!process_alive(pid));
    }

    #[test]
    fn resolves_the_started_executable() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().to_str().unwrap();
        let name = exe.file_name().unwrap().to_str().unwrap().to_string();

        let absolute = [exe.to_str().unwrap().to_string()];
        assert_eq!(
            started_executable(&absolute, "elsewhere"),
            Some(exe.clone())
        );
        assert_eq!(started_executable(&[name], dir), Some(exe.clone()));
        assert_eq!(started_executable(&["no-such-whispr".into()], dir), None);
        assert_eq!(started_executable(&[], dir), None);
    }
}
