use super::commands::ServeList;
use super::sources::{current_dir, registered_config, registered_tracker, repo_list, source};
use gltree::adapters::config::RepoConfig;
use gltree::adapters::repos;
use gltree::serve;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

pub(super) fn serve_command(
    list: Option<ServeList>,
    port: u16,
    snapshot: Option<PathBuf>,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    match list {
        Some(ServeList::Add { path, name }) => {
            let mut list = repo_list()?;
            let (top, remote) = repos::clone_at(&path)?;
            let name = name.unwrap_or_else(|| repos::default_name(&remote).to_string());
            list.add(&name, top.clone())?;
            list.save()?;
            writeln!(out, "registered {name}: {}", top.display())?;
        }
        Some(ServeList::List) => {
            for repo in repo_list()?.repos {
                writeln!(out, "{}  {}", repo.name, repo.path.display())?;
            }
        }
        Some(ServeList::Remove { name }) => {
            let mut list = repo_list()?;
            let gone = list.remove(&name)?;
            list.save()?;
            writeln!(out, "removed {}: {}", gone.name, gone.path.display())?;
        }
        None => {
            let registered = match snapshot {
                Some(_) => vec![],
                None => repo_list()?.repos,
            };
            if registered.is_empty() {
                serve_clone(port, snapshot)?;
            } else {
                serve_registered(port, registered)?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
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

fn serve_clone(port: u16, snapshot: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let config = RepoConfig::of_clone(&current_dir()?)?;
    let (listener, port) = listen(port)?;
    let walk = snapshot.is_none();
    let first = source(snapshot.clone())?;
    let open: serve::Open = Box::new(move || source(snapshot.clone()));
    let app = Arc::new(serve::App::new(open, walk, config, port));
    print_address(port)?;
    eprintln!("gltree: reading the whole tracker");
    let began = std::time::Instant::now();
    app.start(0, Ok(first), move |read| match read {
        Ok(n) => eprintln!(
            "gltree: read {n} families in {:.1} s",
            began.elapsed().as_secs_f64()
        ),
        Err(e) => eprintln!("gltree: the first read failed: {e}"),
    });
    serve::serve(listener, app)?;
    Ok(())
}

fn serve_registered(
    port: u16,
    registered: Vec<repos::Repo>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (listener, port) = listen(port)?;
    let mut shown = Vec::with_capacity(registered.len());
    let mut firsts = Vec::with_capacity(registered.len());
    for repo in registered {
        let first = registered_tracker(&repo.path);
        let (opened, configured) = (repo.path.clone(), repo.path.clone());
        let open: serve::Open = Box::new(move || registered_tracker(&opened));
        let configure: serve::Configure = Box::new(move || registered_config(&configured));
        shown.push(serve::Repo::named(repo.name.clone(), open, configure, true));
        firsts.push((repo.name, first));
    }
    let app = Arc::new(serve::App::registered(shown, port));
    print_address(port)?;
    eprintln!("gltree: reading {} registered repos", firsts.len());
    let began = std::time::Instant::now();
    for (i, (name, first)) in firsts.into_iter().enumerate() {
        app.start(i, first, move |read| match read {
            Ok(n) => eprintln!(
                "gltree: {name}: read {n} families in {:.1} s",
                began.elapsed().as_secs_f64()
            ),
            Err(e) => eprintln!("gltree: {name}: the first read failed: {e}"),
        });
    }
    serve::serve(listener, app)?;
    Ok(())
}
