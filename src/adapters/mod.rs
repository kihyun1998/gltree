//! What sits outside the core: the trackers behind the port and the files gltree reads.

pub mod config;
pub mod gitlab;
mod lock;
pub mod repos;
pub mod settings;
pub mod snapshot;

#[cfg(test)]
fn scratch(area: &str, name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gltree-{}-{area}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
