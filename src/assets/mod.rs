//! Finding and decoding files the game loads.
mod hdr;

pub use hdr::decode_hdr;

use std::path::{Path, PathBuf};

pub fn find_asset(path: &str) -> PathBuf {
    let relative = Path::new(path);
    if relative.is_absolute() || relative.exists() {
        return relative.to_path_buf();
    }
    let mut roots = Vec::new();
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        roots.push(exe_dir.join("../Resources"));
        roots.extend(exe_dir.ancestors().map(Path::to_path_buf));
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    roots
        .into_iter()
        .map(|root| root.join(relative))
        .find(|candidate| candidate.exists())
        .unwrap_or_else(|| relative.to_path_buf())
}
