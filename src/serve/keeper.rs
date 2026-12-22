use crate::adapters::config::RepoConfig;
use crate::adapters::repos;
use crate::adapters::settings::{Change, Settings};
use crate::tracker::{Error, Tracker};
use std::path::Path;

/// What the server needs of the computer it runs on: the repo list and the settings, both read and
/// changed as their files hold them at that moment, and the clones' trackers and configs.
pub trait Keeper: Send + Sync {
    /// The registered repos, in the order they were registered.
    fn registered(&self) -> Result<Vec<repos::Repo>, Error>;

    /// Registers the clone `path` is in, named `name` or after its project, and with `clone_too` the
    /// clone the server was started in before it: both or neither.
    fn register(&self, path: &Path, name: Option<&str>, clone_too: bool) -> Result<(), Error>;

    /// Takes `name` off the list.
    fn unregister(&self, name: &str) -> Result<(), Error>;

    /// The clone the server was started in, under the name it would be registered by; `None` when it
    /// was started outside one.
    fn clone_here(&self) -> Option<repos::Repo>;

    /// Opens the tracker of the clone at `path`.
    fn open(&self, path: &Path) -> Result<Box<dyn Tracker + Send>, Error>;

    /// Reads the config of the clone at `path`.
    fn config(&self, path: &Path) -> Result<RepoConfig, Error>;

    fn settings(&self) -> Result<Settings, Error>;

    /// Makes `change` and returns the settings after it.
    fn change_settings(&self, change: &Change) -> Result<Settings, Error>;

    /// Tells the person who started the server what it is doing.
    fn say(&self, line: &str);
}
