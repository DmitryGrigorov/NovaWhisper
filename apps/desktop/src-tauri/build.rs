use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    embed_gateway_sources();
    // The exe icon and the window icon are read from here at build time.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build();
}

/// Embed the gateway's Python sources into the executable so a single-file
/// release can unpack a matching gateway for the local-models setup guide
/// (see `src/local_setup.rs`). Tests, logs, venvs and caches are left out.
fn embed_gateway_sources() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let gateway = manifest.join("../../../server/gateway");
    println!("cargo:rerun-if-changed={}", gateway.join("app").display());

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    collect_py(&gateway.join("app"), "app", &mut files);
    if let Ok(entries) = std::fs::read_dir(&gateway) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let wanted = name == "run_gateway.py"
                || (name.starts_with("requirements") && name.ends_with(".txt"));
            if wanted && entry.path().is_file() {
                files.push((name, entry.path()));
            }
        }
    }
    files.sort();

    // FNV-1a over names and contents: changes whenever the sources change,
    // so an unpacked copy can be refreshed even when the version is the same.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let mut out = String::from("pub static GATEWAY_FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        eat(name.as_bytes());
        eat(&std::fs::read(path).unwrap_or_default());
        let abs = path.canonicalize().unwrap_or_else(|_| path.clone());
        writeln!(
            out,
            "    ({name:?}, include_bytes!({:?})),",
            abs.display().to_string()
        )
        .unwrap();
    }
    out.push_str("];\n");
    writeln!(
        out,
        "pub const GATEWAY_FINGERPRINT: &str = \"{hash:016x}\";"
    )
    .unwrap();

    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("gateway_src.rs");
    std::fs::write(dest, out).unwrap();
}

fn collect_py(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() {
            if name != "__pycache__" {
                collect_py(&path, &format!("{prefix}/{name}"), files);
            }
        } else if name.ends_with(".py") {
            files.push((format!("{prefix}/{name}"), path));
        }
    }
}
