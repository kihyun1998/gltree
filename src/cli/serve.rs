use super::commands::ServeList;
use super::sources::{
    current_dir, registered_config, registered_tracker, repo_list_file, settings_file, source,
};
use gltree::adapters::config::RepoConfig;
use gltree::adapters::repos::{self, RepoList, Wanted};
use gltree::adapters::settings::{Change, Settings};
use gltree::serve;
use gltree::tracker::{Error, Tracker};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

pub(super) fn serve_command(
    list: Option<ServeList>,
    port: u16,
    snapshot: Option<PathBuf>,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    match list {
        Some(ServeList::Add { path, name }) => {
            let wanted = [Wanted { path, name }];
            for repo in repos::register(&repo_list_file()?, &wanted, "give another with --name")? {
                writeln!(out, "registered {}: {}", repo.name, repo.path.display())?;
            }
        }
        Some(ServeList::List) => {
            for repo in RepoList::load(&repo_list_file()?)?.repos {
                writeln!(out, "{}  {}", repo.name, repo.path.display())?;
            }
        }
        Some(ServeList::Remove { name }) => {
            let gone = RepoList::change(&repo_list_file()?, |list| list.remove(&name))?;
            writeln!(out, "removed {}: {}", gone.name, gone.path.display())?;
        }
        None => match snapshot {
            Some(file) => serve_alone(port, Some(file))?,
            None if RepoList::load(&repo_list_file()?)?.repos.is_empty() => {
                serve_alone(port, None)?
            }
            None => serve_registered(port)?,
        },
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Default)]
struct HomeKeeper {
    here: OnceLock<Option<repos::Repo>>,
}

impl serve::Keeper for HomeKeeper {
    fn registered(&self) -> Result<Vec<repos::Repo>, Error> {
        Ok(RepoList::load(&repo_list_file()?)?.repos)
    }

    fn register(&self, path: &Path, name: Option<&str>, clone_too: bool) -> Result<(), Error> {
        let here = clone_too.then(|| self.clone_here()).flatten();
        let mut wanted: Vec<Wanted> = here
            .into_iter()
            .map(|here| Wanted {
                path: here.path,
                name: None,
            })
            .collect();
        wanted.push(Wanted {
            path: path.to_path_buf(),
            name: name.map(String::from),
        });
        repos::register(&repo_list_file()?, &wanted, "give another name").map(|_| ())
    }

    fn unregister(&self, name: &str) -> Result<(), Error> {
        RepoList::change(&repo_list_file()?, |list| list.remove(name)).map(|_| ())
    }

    fn clone_here(&self) -> Option<repos::Repo> {
        self.here
            .get_or_init(|| {
                let (path, remote) = repos::clone_at(&current_dir().ok()?).ok()?;
                let name = repos::default_name(&remote).to_string();
                Some(repos::Repo { name, path })
            })
            .clone()
    }

    fn open(&self, path: &Path) -> Result<Box<dyn Tracker + Send>, Error> {
        registered_tracker(path)
    }

    fn config(&self, path: &Path) -> Result<RepoConfig, Error> {
        registered_config(path)
    }

    fn settings(&self) -> Result<Settings, Error> {
        Settings::load(&settings_file()?)
    }

    fn change_settings(&self, change: &Change) -> Result<Settings, Error> {
        Settings::change(&settings_file()?, change)
    }

    fn say(&self, line: &str) {
        eprintln!("gltree: {line}");
    }
}

fn listen(port: u16) -> Result<(std::net::TcpListener, u16), Box<dyn std::error::Error>> {
    let listener = serve::bind(port).map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

fn print_address(port: u16) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "http://127.0.0.1:{port}/")?;
    out.flush()
}

fn serve_alone(port: u16, snapshot: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let config = RepoConfig::of_clone(&current_dir()?)?;
    let (listener, port) = listen(port)?;
    let first = source(snapshot.clone())?;
    let keeper = Arc::new(HomeKeeper::default());
    let app = Arc::new(match snapshot {
        None => serve::App::of_clone(Box::new(|| source(None)), config, keeper, port),
        Some(_) => serve::App::of_snapshot(
            Box::new(move || source(snapshot.clone())),
            config,
            keeper,
            port,
        ),
    });
    print_address(port)?;
    app.start(first);
    serve::serve(listener, app)?;
    Ok(())
}

fn serve_registered(port: u16) -> Result<(), Box<dyn std::error::Error>> {
    let (listener, port) = listen(port)?;
    let app = Arc::new(serve::App::of_registered(
        Arc::new(HomeKeeper::default()),
        port,
    ));
    print_address(port)?;
    app.sync();
    serve::serve(listener, app)?;
    Ok(())
}
