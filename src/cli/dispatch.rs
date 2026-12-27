use super::commands::{Cli, Command, InClone};
use super::serve::serve_command;
use super::sources::{current_dir, server, source};
use gltree::adapters::config::RepoConfig;
use gltree::adapters::snapshot::SnapshotFile;
use gltree::core::check;
use gltree::core::derived;
use gltree::core::item::State;
use gltree::core::migrate;
use gltree::core::roots;
use gltree::core::show;
use gltree::core::tree;
use gltree::core::versions;
use gltree::core::write;
use gltree::update;
use std::io::Write;
use std::process::ExitCode;

pub fn run(cli: Cli) -> Result<ExitCode, Box<dyn std::error::Error>> {
    match cli.command {
        Command::Serve {
            list,
            port,
            snapshot,
        } => serve_command(list, port, snapshot),
        Command::Update { check, force } => {
            let mode = if check {
                update::Mode::Check
            } else if force {
                update::Mode::ForceInstall
            } else {
                update::Mode::Install
            };
            let report = update::update(mode)?;
            let mut out = std::io::stdout().lock();
            for line in update::render(&report) {
                writeln!(out, "{line}")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::InClone(command) => run_in_clone(command),
    }
}

fn run_in_clone(command: InClone) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let config = RepoConfig::of_clone(&current_dir()?)?;
    let scheme = config.scheme();
    let policy = config.policy();
    let rules = write::Rules {
        opted_in: config.present,
        policy: policy.as_ref(),
        extra_keys: &config.extra_keys,
    };
    let mut out = std::io::stdout().lock();
    match command {
        InClone::Tree {
            root,
            all,
            snapshot,
            json,
        } => {
            let tracker = source(snapshot.clone())?;
            let nodes = match (snapshot, root) {
                (None, Some(r)) => tree::live_tree(tracker.as_ref(), scheme.as_ref(), r)?,
                (_, Some(_)) => tree::tree(tracker.as_ref(), scheme.as_ref(), root)?,
                (_, None) => {
                    let nodes = tree::tree(tracker.as_ref(), scheme.as_ref(), None)?;
                    if all {
                        nodes
                    } else {
                        tree::with_open_work(nodes)
                    }
                }
            };
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&tree::to_json(&nodes))?
                )?;
            } else {
                for line in tree::render(&nodes) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Check { snapshot, json } => {
            let items = source(snapshot)?.all_items()?;
            let found = check::check_with(
                &items,
                scheme.as_ref(),
                policy.as_ref(),
                &config.extra_keys,
                &config.old_head_keys,
                config
                    .badges
                    .iter()
                    .find(|b| b.version)
                    .map(|b| versions::VersionAxis {
                        prefix: &b.prefix,
                        dropped: &b.dropped,
                    }),
            );
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&check::to_json(&found))?
                )?;
            } else {
                for line in check::render(&found) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(if found.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        InClone::New {
            parent,
            from,
            related,
            blocked_by,
            title,
            body_file,
            labels,
            json,
        } => {
            let bytes =
                std::fs::read(&body_file).map_err(|e| format!("{}: {e}", body_file.display()))?;
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("{} is not UTF-8", body_file.display()))?;
            let labels = write::split_labels(&labels);
            config.require_opt_in()?;
            let refs = write::Refs {
                parent,
                from,
                related,
                blocked_by,
            };
            let made = write::new_item(&server()?, &rules, &refs, &title, &text, &labels)?;
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&write::new_json(&made))?
                )?;
            } else {
                let place = made
                    .link
                    .map_or("(a root)".to_string(), |(p, _)| format!("under #{p}"));
                let found = made.from.map_or(String::new(), |f| format!(", from #{f}"));
                writeln!(
                    out,
                    "#{} {place}{found}: {}",
                    made.created.iid, made.created.url
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Edit {
            item,
            add_related,
            remove_related,
            add_blocked_by,
            remove_blocked_by,
            set_extra,
            json,
        } => {
            let edits = write::Edits {
                add_related,
                remove_related,
                add_blocked_by,
                remove_blocked_by,
                set_extra,
            };
            if edits == write::Edits::default() {
                return Err(
                    "edit needs at least one --add-*, --remove-* or --set-extra flag".into(),
                );
            }
            config.require_opt_in()?;
            let e = write::edit_item(&server()?, &rules, item, &edits)?;
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&write::edited_json(&e))?
                )?;
            } else {
                let list = |ns: &[u64]| {
                    let ns: Vec<String> = ns.iter().map(|n| format!("#{n}")).collect();
                    format!("[{}]", ns.join(", "))
                };
                let verb = if e.changed { "now" } else { "already" };
                writeln!(
                    out,
                    "#{} {verb} related {} blocked_by {}",
                    e.iid,
                    list(&e.related),
                    list(&e.blocked_by)
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Move {
            item,
            to,
            to_root: _,
            json,
        } => {
            config.require_opt_in()?;
            let m = write::move_item(&server()?, &rules, item, to)?;
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&write::moved_json(&m))?
                )?;
            } else {
                let name =
                    |p: Option<u64>| p.map_or("a root".to_string(), |p| format!("under #{p}"));
                if m.changed {
                    writeln!(
                        out,
                        "#{} moved from {} to {}",
                        m.iid,
                        name(m.from),
                        name(m.to)
                    )?;
                } else {
                    writeln!(out, "#{} is already {}; nothing written", m.iid, name(m.to))?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Roots {
            open,
            closed,
            labels,
            without,
            closed_since,
            closed_until,
            snapshot,
            json,
        } => {
            let filter = roots::Filter {
                state: if open {
                    Some(State::Open)
                } else if closed {
                    Some(State::Closed)
                } else {
                    None
                },
                labels,
                without,
                closed_since,
                closed_until,
            };
            let items = source(snapshot)?.all_items()?;
            let found = roots::roots(&items, scheme.as_ref(), &filter)?;
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&roots::to_json(&found, &tree::states(&items)))?
                )?;
            } else {
                for line in roots::render(&found) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Migrate {
            from_word,
            related_word,
            snapshot,
            out: save,
            apply,
            json,
        } => {
            if apply {
                config.require_opt_in()?;
            }
            let mut words = migrate::Words::default();
            words.from.extend(from_word);
            words.related.extend(related_word);
            let tracker = source(snapshot)?;
            let items = tracker.all_items()?;
            let plan = migrate::plan(&items, &words, &config.extra_keys)?;
            if let Some(path) = save {
                let after = migrate::applied(&items, &plan);
                SnapshotFile::save(&path, &after)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            }
            if apply {
                migrate::apply(tracker.as_ref(), &plan)?;
            }
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&migrate::to_json(&plan, apply))?
                )?;
            } else {
                for line in migrate::render(&plan, apply) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Sync {
            item,
            dry_run,
            json,
        } => {
            if !dry_run {
                config.require_opt_in()?;
            }
            let tracker = server()?;
            let changes = match item {
                Some(n) => derived::sync_one(&tracker, &config.extra_keys, n, dry_run)?,
                None => derived::sync_all(&tracker, &config.extra_keys, dry_run)?,
            };
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&derived::to_json(&changes, dry_run))?
                )?;
            } else {
                for line in derived::render(&changes, dry_run) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Show {
            item,
            snapshot,
            json,
        } => {
            let item = source(snapshot)?.item_with_comments(item)?;
            if json {
                writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&show::to_json(&item))?
                )?;
            } else {
                for line in show::render(&item) {
                    writeln!(out, "{line}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        InClone::Snapshot { out: path } => {
            let items = server()?.items_with_comments()?;
            SnapshotFile::save(&path, &items).map_err(|e| format!("{}: {e}", path.display()))?;
            writeln!(out, "{} items -> {}", items.len(), path.display())?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
