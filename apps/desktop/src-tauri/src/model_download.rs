//! How much of a speech model has been downloaded so far.
//!
//! The gateway serves nothing until its model is loaded, so it cannot report
//! its own download. The numbers are read from the Hugging Face hub cache
//! instead: a file being downloaded is `blobs/<hash>.incomplete` inside the
//! model's `models--<org>--<name>` folder. A finished file stays in `blobs`
//! or, where symlinks are unavailable (the usual case on Windows), moves to
//! `snapshots/<revision>/`.
//!
//! This relies on plain HTTP downloads, which grow the file as data arrives;
//! `gateway.rs` starts the gateway with `HF_HUB_DISABLE_XET=1` for that.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

const INCOMPLETE: &str = "incomplete";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub downloaded: u64,
    /// Full size of the download, when the cache says what it is.
    pub total: Option<u64>,
}

/// Watches the hub cache from the moment a gateway is started.
pub struct DownloadWatch {
    hub: Option<PathBuf>,
    /// Unfinished files left by earlier, aborted downloads and their sizes.
    /// A model counts as downloading only when such a file is new or grows.
    baseline: HashMap<PathBuf, u64>,
    /// Model folders seen downloading since the watch started.
    active: HashSet<PathBuf>,
}

impl DownloadWatch {
    pub fn start() -> Self {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
        Self::at(hub_cache_dir(|key| std::env::var_os(key), home))
    }

    fn at(hub: Option<PathBuf>) -> Self {
        let mut baseline = HashMap::new();
        if let Some(hub) = &hub {
            for model in model_dirs(hub) {
                for (path, size) in blobs(&model) {
                    if is_incomplete(&path) {
                        baseline.insert(path, size);
                    }
                }
            }
        }
        Self {
            hub,
            baseline,
            active: HashSet::new(),
        }
    }

    /// Progress of every model that is being downloaded, or `None` when
    /// nothing has been downloaded since the watch started (the model was
    /// already in the cache, or is not a Hugging Face model at all).
    pub fn progress(&mut self) -> Option<Progress> {
        let hub = self.hub.as_ref()?;
        let mut downloaded = 0;
        let mut total = Some(0);
        for model in model_dirs(hub) {
            let unfinished = blobs(&model);
            let downloading = unfinished
                .iter()
                .any(|(path, size)| is_incomplete(path) && self.baseline.get(path) != Some(size));
            if downloading {
                self.active.insert(model.clone());
            }
            if self.active.contains(&model) {
                let blobs: u64 = unfinished.iter().map(|(_, size)| size).sum();
                downloaded += blobs + snapshot_bytes(&model.join("snapshots"));
                total = total
                    .zip(expected_bytes(&model))
                    .map(|(sum, size)| sum + size);
            }
        }
        if self.active.is_empty() {
            return None;
        }
        Some(Progress {
            downloaded,
            // A listing that does not cover what is on disk is not the one
            // being downloaded; better no total than a wrong one.
            total: total.filter(|total| *total >= downloaded),
        })
    }
}

/// Full size of a faster-whisper model, from the file listing that
/// `huggingface_hub` saves as `trees/<revision>.json` before it downloads.
/// `None` when there is no listing (older library versions) or the folder
/// holds something other than a CTranslate2 Whisper model.
fn expected_bytes(model: &Path) -> Option<u64> {
    let newest = fs::read_dir(model.join("trees"))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .max_by_key(|path| fs::metadata(path).and_then(|meta| meta.modified()).ok())?;
    let listing: serde_json::Value = serde_json::from_slice(&fs::read(newest).ok()?).ok()?;
    let files = listing.get("files")?.as_object()?;
    files.get("model.bin")?;
    files
        .iter()
        .filter(|(name, _)| is_model_file(name))
        .map(|(_, file)| file.get("size")?.as_u64())
        .sum()
}

/// The files faster-whisper downloads (`faster_whisper.utils.download_model`).
fn is_model_file(name: &str) -> bool {
    matches!(
        name,
        "config.json" | "preprocessor_config.json" | "model.bin" | "tokenizer.json"
    ) || (name.starts_with("vocabulary.") && !name.contains('/'))
}

/// The hub cache folder, resolved the way `huggingface_hub` does it.
fn hub_cache_dir(
    env: impl Fn(&str) -> Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let var = |key: &str| env(key).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("HF_HUB_CACHE").or_else(|| var("HUGGINGFACE_HUB_CACHE")) {
        return Some(dir);
    }
    if let Some(dir) = var("HF_HOME") {
        return Some(dir.join("hub"));
    }
    let cache = var("XDG_CACHE_HOME").or_else(|| {
        home.filter(|h| !h.is_empty())
            .map(|h| PathBuf::from(h).join(".cache"))
    })?;
    Some(cache.join("huggingface").join("hub"))
}

fn model_dirs(hub: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(hub) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("models--"))
        })
        .collect()
}

/// Files in a model's `blobs` folder with their current sizes.
fn blobs(model: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(model.join("blobs")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            // Not `entry.metadata()`: on Windows the directory listing lags
            // behind a file that is still being written.
            let meta = fs::metadata(&path).ok()?;
            meta.is_file().then_some((path, meta.len()))
        })
        .collect()
}

/// Size of the real files under `snapshots`; links into `blobs` are skipped
/// so nothing is counted twice.
fn snapshot_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => snapshot_bytes(&path),
                Ok(meta) if meta.is_file() => meta.len(),
                _ => 0,
            }
        })
        .sum()
}

fn is_incomplete(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == INCOMPLETE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_hub(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("whispr-hub-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    impl DownloadWatch {
        fn downloaded_bytes(&mut self) -> Option<u64> {
            self.progress().map(|progress| progress.downloaded)
        }
    }

    fn write_listing(hub: &Path, model: &str, json: &str) {
        let dir = hub.join(model).join("trees");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("rev.json"), json).unwrap();
    }

    #[test]
    fn total_comes_from_the_saved_file_listing() {
        let hub = temp_hub("total");
        let mut watch = DownloadWatch::at(Some(hub.clone()));
        write(&hub, "models--a--new", "weights.incomplete", 100);
        // No listing yet: only the downloaded amount is known.
        assert_eq!(
            watch.progress(),
            Some(Progress {
                downloaded: 100,
                total: None
            })
        );

        // README and the checkpoint copy are not downloaded and not counted.
        write_listing(
            &hub,
            "models--a--new",
            r#"{"format_version": 1, "files": {
                "README.md": {"size": 7000},
                ".ipynb_checkpoints/config-checkpoint.json": {"size": 9000},
                "config.json": {"size": 20},
                "preprocessor_config.json": {"size": 5},
                "model.bin": {"size": 900},
                "tokenizer.json": {"size": 50},
                "vocabulary.json": {"size": 25}}}"#,
        );
        assert_eq!(
            watch.progress(),
            Some(Progress {
                downloaded: 100,
                total: Some(1000)
            })
        );

        // More on disk than the listing covers: the total is not trusted.
        write(&hub, "models--a--new", "weights.incomplete", 1200);
        assert_eq!(
            watch.progress(),
            Some(Progress {
                downloaded: 1200,
                total: None
            })
        );
        fs::remove_dir_all(hub).unwrap();
    }

    #[test]
    fn listing_of_another_kind_of_model_gives_no_total() {
        let hub = temp_hub("other-kind");
        write_listing(
            &hub,
            "models--a--mlx",
            r#"{"files": {"weights.npz": {"size": 900}, "config.json": {"size": 20}}}"#,
        );
        assert_eq!(expected_bytes(&hub.join("models--a--mlx")), None);
        write_listing(&hub, "models--a--broken", "not json");
        assert_eq!(expected_bytes(&hub.join("models--a--broken")), None);
        assert_eq!(expected_bytes(&hub.join("models--a--none")), None);
        fs::remove_dir_all(hub).unwrap();
    }

    fn write(hub: &Path, model: &str, blob: &str, bytes: usize) {
        let dir = hub.join(model).join("blobs");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(blob), vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn cache_dir_follows_huggingface_rules() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        let home = || Some(OsString::from("home"));
        assert_eq!(
            hub_cache_dir(env(&[("HF_HUB_CACHE", "a"), ("HF_HOME", "b")]), home()),
            Some(PathBuf::from("a"))
        );
        assert_eq!(
            hub_cache_dir(env(&[("HF_HOME", "b"), ("XDG_CACHE_HOME", "c")]), home()),
            Some(Path::new("b").join("hub"))
        );
        assert_eq!(
            hub_cache_dir(env(&[("XDG_CACHE_HOME", "c")]), home()),
            Some(Path::new("c").join("huggingface").join("hub"))
        );
        assert_eq!(
            hub_cache_dir(env(&[("HF_HOME", "")]), home()),
            Some(
                Path::new("home")
                    .join(".cache")
                    .join("huggingface")
                    .join("hub")
            )
        );
        assert_eq!(hub_cache_dir(env(&[]), None), None);
    }

    #[test]
    fn cached_model_reports_nothing() {
        let hub = temp_hub("cached");
        write(&hub, "models--a--ready", "aaa", 500);
        let mut watch = DownloadWatch::at(Some(hub.clone()));
        assert_eq!(watch.downloaded_bytes(), None);
        fs::remove_dir_all(hub).unwrap();
    }

    #[test]
    fn counts_the_model_being_downloaded() {
        let hub = temp_hub("downloading");
        write(&hub, "models--a--ready", "aaa", 500);
        // Left over from an aborted download before the gateway started.
        write(&hub, "models--b--stale", "bbb.incomplete", 70);
        let mut watch = DownloadWatch::at(Some(hub.clone()));
        assert_eq!(watch.downloaded_bytes(), None);

        write(&hub, "models--c--new", "config", 10);
        write(&hub, "models--c--new", "weights.incomplete", 100);
        assert_eq!(watch.downloaded_bytes(), Some(110));

        write(&hub, "models--c--new", "weights.incomplete", 300);
        assert_eq!(watch.downloaded_bytes(), Some(310));

        // The finished file moves to the snapshot (no symlinks); the total stays.
        let model = hub.join("models--c--new");
        let snapshot = model.join("snapshots").join("rev");
        fs::create_dir_all(&snapshot).unwrap();
        fs::rename(
            model.join("blobs").join("weights.incomplete"),
            snapshot.join("model.bin"),
        )
        .unwrap();
        assert_eq!(watch.downloaded_bytes(), Some(310));

        // A resumed download counts what was already on disk.
        write(&hub, "models--b--stale", "bbb.incomplete", 90);
        assert_eq!(watch.downloaded_bytes(), Some(400));
        fs::remove_dir_all(hub).unwrap();
    }

    #[test]
    fn missing_cache_reports_nothing() {
        let mut watch = DownloadWatch::at(Some(PathBuf::from("no-such-whispr-hub")));
        assert_eq!(watch.downloaded_bytes(), None);
        assert_eq!(DownloadWatch::at(None).downloaded_bytes(), None);
    }
}
