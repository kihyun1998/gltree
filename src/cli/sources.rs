use gltree::adapters::config::{self, RepoConfig};
use gltree::adapters::gitlab::GitLab;
use gltree::adapters::gitlab::login;
use gltree::adapters::gitlab::remote::Remote;
use gltree::adapters::repos::RepoList;
use gltree::adapters::settings::Settings;
use gltree::adapters::snapshot::SnapshotFile;
use gltree::tracker::{Error as TrackerError, Tracker};
use std::path::{Path, PathBuf};

fn unreadable_dir(e: std::io::Error) -> TrackerError {
    TrackerError::unreadable("the current directory", e.to_string())
}

pub(super) fn current_dir() -> Result<PathBuf, TrackerError> {
    std::env::current_dir().map_err(unreadable_dir)
}

/// The tracker of the clone gltree runs in, through the user's glab login.
pub(super) fn server() -> Result<GitLab, TrackerError> {
    server_in(&current_dir()?)
}

fn server_in(dir: &Path) -> Result<GitLab, TrackerError> {
    let remote = Remote::of_clone(dir)?;
    let env = |k: &str| std::env::var(k).ok();
    let yaml = login::read_glab_config(&login::glab_config_paths(&env, std::env::home_dir()))?;
    let login = login::login(yaml.as_deref(), &remote.host, &env)?;
    GitLab::new(login, &remote.path)
}

/// The snapshot when one is named, else the server.
pub(super) fn source(snapshot: Option<PathBuf>) -> Result<Box<dyn Tracker + Send>, TrackerError> {
    Ok(match snapshot {
        Some(path) => Box::new(SnapshotFile::open(path)?),
        None => Box::new(server()?),
    })
}

fn home() -> Result<PathBuf, TrackerError> {
    std::env::home_dir()
        .ok_or_else(|| TrackerError::unreadable("the home folder", "the system names none"))
}

pub(super) fn repo_list_file() -> Result<PathBuf, TrackerError> {
    Ok(RepoList::file_in(&home()?))
}

pub(super) fn settings_file() -> Result<PathBuf, TrackerError> {
    Ok(Settings::file_in(&home()?))
}

fn registered_clone(path: &Path) -> Result<(), TrackerError> {
    if path.is_dir() {
        return Ok(());
    }
    Err(TrackerError::unreadable(
        format!("the clone {}", path.display()),
        "it is not there",
    ))
}

pub(super) fn registered_config(path: &Path) -> Result<RepoConfig, TrackerError> {
    registered_clone(path)?;
    RepoConfig::of_clone(path).map_err(|e| {
        TrackerError::Refused(format!("{}: {}", path.join(config::FILE).display(), e.0))
    })
}

pub(super) fn registered_tracker(path: &Path) -> Result<Box<dyn Tracker + Send>, TrackerError> {
    registered_clone(path)?;
    Ok(Box::new(server_in(path)?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_registered_config_that_fails_is_named_by_its_path_with_no_verb_of_ours() {
        let dir =
            std::env::temp_dir().join(format!("gltree-{}-registered-config", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&dir)
                .status()
                .unwrap()
                .success()
        );
        let file = dir.join(".gltree.toml");
        let named = format!("{}: ", file.display());
        std::fs::create_dir_all(&file).unwrap();
        let unread = super::registered_config(&dir).unwrap_err().to_string();
        std::fs::remove_dir_all(&file).unwrap();
        std::fs::write(&file, "state_policy = \"nope\"\n").unwrap();
        let refused = super::registered_config(&dir).unwrap_err().to_string();
        let _ = std::fs::remove_dir_all(&dir);
        for m in [&unread, &refused] {
            assert!(m.starts_with(&named), "{m}");
            assert!(
                !m.contains("malformed") && !m.contains("cannot read"),
                "{m}"
            );
        }
        assert!(refused.contains("unknown state_policy"), "{refused}");
    }

    #[test]
    fn a_current_directory_that_cannot_be_read_is_named() {
        let m = super::unreadable_dir(std::io::Error::other("gone")).to_string();
        assert_eq!(m, "cannot read the current directory: gone");
    }
}
