//! Local-models setup for single-file releases.
//!
//! The release executable carries the gateway's Python sources (embedded by
//! `build.rs`). When no gateway is available any other way, they are unpacked
//! to `config_dir/whispr/gateway`; the user then creates a `.venv` there by
//! following the in-app guide, and `gateway.rs` starts it like a repo checkout.
//! This module also reports what the guide needs to show: Python, GPU driver,
//! and the exact commands for this machine.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use whispr_core::AppConfig;

include!(concat!(env!("OUT_DIR"), "/gateway_src.rs"));

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/DmitryGrigorov/NovaWhisper/releases";
const PYTHON_URL: &str = "https://www.python.org/downloads/";
const NVIDIA_URL: &str = "https://www.nvidia.com/Download/index.aspx";
const MARKER: &str = ".whispr-gateway-version";

#[derive(Serialize)]
pub struct LocalSetupInfo {
    pub version: &'static str,
    /// "windows" | "macos" | "linux"
    pub platform: &'static str,
    /// What the app would start right now; `None` = nothing usable yet.
    pub gateway: Option<String>,
    /// Folder the guide's commands run in.
    pub gateway_dir: String,
    pub sources_ready: bool,
    pub venv_ready: bool,
    /// e.g. "Python 3.12.4"; `None` when no interpreter was found.
    pub python: Option<String>,
    /// False when the found Python is older than 3.11.
    pub python_supported: bool,
    /// e.g. "NVIDIA GeForce RTX 3060, 610.74"; `None` without `nvidia-smi`.
    pub gpu: Option<String>,
    pub commands_gpu: String,
    pub commands_cpu: String,
    pub log_path: String,
}

/// `config_dir/whispr/gateway` — where the embedded sources are unpacked.
pub fn user_gateway_dir() -> Option<PathBuf> {
    Some(AppConfig::path().ok()?.parent()?.join("gateway"))
}

pub fn venv_python(gateway_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        gateway_dir.join(".venv").join("Scripts").join("python.exe")
    } else {
        gateway_dir.join(".venv").join("bin").join("python")
    }
}

fn stamp() -> String {
    format!("{VERSION} {GATEWAY_FINGERPRINT}")
}

pub fn sources_current(dir: &Path) -> bool {
    dir.join("app").join("main.py").is_file()
        && std::fs::read_to_string(dir.join(MARKER)).is_ok_and(|s| s.trim() == stamp())
}

/// Write the embedded gateway sources into `dir` if they are missing or come
/// from another build. The user's `.venv` in the same folder is left alone.
pub fn unpack_sources(dir: &Path) -> std::io::Result<()> {
    if sources_current(dir) {
        return Ok(());
    }
    // Drop the previous copy so files removed from the gateway do not linger.
    let app = dir.join("app");
    if app.is_dir() {
        std::fs::remove_dir_all(&app)?;
    }
    for (name, bytes) in GATEWAY_FILES {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    std::fs::write(dir.join(MARKER), stamp())
}

/// URL behind a guide link. Only these fixed pages can be opened from the UI.
pub fn link_url(key: &str) -> Option<&'static str> {
    match key {
        "releases" => Some(RELEASES_URL),
        "python" => Some(PYTHON_URL),
        "nvidia" => Some(NVIDIA_URL),
        _ => None,
    }
}

pub fn open_link(key: &str) -> Result<(), String> {
    let url = link_url(key).ok_or_else(|| format!("unknown link {key:?}"))?;
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("explorer.exe");
        c.arg(url);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Numeric parts of a version: "v2.0.1-beta.3" → [2, 0, 1].
fn version_numbers(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (version_numbers(latest), version_numbers(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

/// First line of a tool's output, or `None` when it is missing or fails.
fn probe(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    // Old Pythons print the version to stderr.
    let text = if out.stdout.is_empty() {
        out.stderr
    } else {
        out.stdout
    };
    let line = String::from_utf8_lossy(&text)
        .lines()
        .next()?
        .trim()
        .to_string();
    (!line.is_empty()).then_some(line)
}

/// (launcher to use in the commands, "Python 3.x.y").
fn find_python() -> Option<(&'static str, String)> {
    let candidates: &[&str] = if cfg!(windows) {
        &["py", "python"]
    } else {
        &["python3", "python"]
    };
    candidates.iter().find_map(|launcher| {
        let version = probe(launcher, &["--version"])?;
        version
            .starts_with("Python 3")
            .then_some((*launcher, version))
    })
}

/// The gateway needs Python 3.11 or newer. There is no upper bound: wheels
/// for a brand-new Python can lag, but that shows up as a pip error, and a
/// newer interpreter usually works (3.14 does).
fn python_supported(version: &str) -> bool {
    let numbers = version_numbers(version.trim_start_matches("Python").trim());
    numbers.first() == Some(&3) && numbers.get(1).is_some_and(|minor| *minor >= 11)
}

fn setup_commands(dir: &Path, launcher: &str, backend: &str) -> String {
    let dir = dir.display();
    if cfg!(windows) {
        format!(
            "cd \"{dir}\"\n\
             {launcher} -m venv .venv\n\
             .\\.venv\\Scripts\\python.exe -m pip install --upgrade pip\n\
             .\\.venv\\Scripts\\pip.exe install -r requirements.txt -r {backend}"
        )
    } else {
        format!(
            "cd \"{dir}\"\n\
             {launcher} -m venv .venv\n\
             ./.venv/bin/python -m pip install --upgrade pip\n\
             ./.venv/bin/pip install -r requirements.txt -r {backend}"
        )
    }
}

/// Collect everything the setup guide shows. `gateway` is what the app would
/// start now (from `gateway::describe_launch`).
pub fn info(gateway: Option<String>) -> LocalSetupInfo {
    let dir = user_gateway_dir().unwrap_or_else(|| PathBuf::from("gateway"));
    let python = find_python();
    let launcher = python.as_ref().map_or(
        if cfg!(windows) { "py" } else { "python3" },
        |(launcher, _)| launcher,
    );
    let platform = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    // Windows: CUDA DLL wheels. macOS: MLX (Apple GPU). Linux: faster-whisper
    // uses a system CUDA install when present.
    let gpu_requirements = match platform {
        "windows" => "requirements-local.txt",
        "macos" => "requirements-mlx.txt",
        _ => "requirements-faster.txt",
    };
    LocalSetupInfo {
        version: VERSION,
        platform,
        gateway,
        sources_ready: sources_current(&dir),
        venv_ready: venv_python(&dir).is_file(),
        python_supported: python.as_ref().is_some_and(|(_, v)| python_supported(v)),
        python: python.map(|(_, v)| v),
        gpu: probe(
            "nvidia-smi",
            &["--query-gpu=name,driver_version", "--format=csv,noheader"],
        ),
        commands_gpu: setup_commands(&dir, launcher, gpu_requirements),
        commands_cpu: setup_commands(&dir, launcher, "requirements-faster.txt"),
        log_path: AppConfig::path()
            .ok()
            .and_then(|p| Some(p.parent()?.join("gateway.log").display().to_string()))
            .unwrap_or_default(),
        gateway_dir: dir.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_the_gateway_entry_points() {
        let names: Vec<&str> = GATEWAY_FILES.iter().map(|(n, _)| *n).collect();
        for wanted in [
            "app/main.py",
            "app/providers/whisper_local.py",
            "requirements.txt",
            "requirements-local.txt",
            "run_gateway.py",
        ] {
            assert!(names.contains(&wanted), "{wanted} is not embedded");
        }
        assert!(names
            .iter()
            .all(|n| !n.contains("tests") && !n.ends_with(".log")));
    }

    #[test]
    fn unpack_writes_sources_once_and_refreshes_stale_copies() {
        let dir = std::env::temp_dir().join(format!("whispr-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!sources_current(&dir));

        unpack_sources(&dir).unwrap();
        assert!(sources_current(&dir));
        assert!(dir.join("app").join("providers").join("base.py").is_file());

        // A copy from another build is replaced; stray files in app/ go away,
        // the user's venv stays.
        std::fs::write(dir.join(MARKER), "0.0.0 old").unwrap();
        std::fs::write(dir.join("app").join("removed.py"), "").unwrap();
        std::fs::create_dir_all(dir.join(".venv")).unwrap();
        assert!(!sources_current(&dir));
        unpack_sources(&dir).unwrap();
        assert!(sources_current(&dir));
        assert!(!dir.join("app").join("removed.py").exists());
        assert!(dir.join(".venv").is_dir());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_comparison() {
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0-beta.2", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn python_version_range() {
        assert!(python_supported("Python 3.12.4"));
        assert!(python_supported("Python 3.11.0"));
        assert!(python_supported("Python 3.13.1"));
        assert!(python_supported("Python 3.14.0"));
        assert!(!python_supported("Python 3.10.9"));
        assert!(!python_supported("Python 2.7.18"));
    }

    #[test]
    fn only_known_links_open() {
        assert_eq!(link_url("releases"), Some(RELEASES_URL));
        assert!(link_url("python").is_some());
        assert!(link_url("https://example.com").is_none());
    }

    #[test]
    fn commands_use_the_gateway_folder_and_backend() {
        let cmds = setup_commands(Path::new("some dir"), "py", "requirements-local.txt");
        assert!(cmds.starts_with("cd \"some dir\"\n"));
        assert!(cmds.contains("py -m venv .venv"));
        assert!(cmds.ends_with("-r requirements.txt -r requirements-local.txt"));
    }
}
