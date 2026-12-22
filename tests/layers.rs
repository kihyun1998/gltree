use std::path::{Path, PathBuf};

const INNER_LAYERS: &[&str] = &["src/core", "src/tracker"];

const OUTER_LAYER: &str = "adapters";

#[test]
fn the_core_and_the_tracker_port_name_no_adapter() {
    let mut found = Vec::new();
    for layer in INNER_LAYERS {
        let files = rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join(layer));
        assert!(
            !files.is_empty(),
            "{layer} holds no Rust file, so this check reads nothing"
        );
        for path in files {
            let source = std::fs::read_to_string(&path).unwrap();
            for (line, text) in lines_naming(&source, OUTER_LAYER) {
                found.push(format!("{}:{line}: {text}", path.display()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the core or the tracker port names an adapter:\n{}\n\
         Pass in what the adapter knows, or let the caller outside word it \
         (#54; docs/map/README.md, \"The shape\").",
        found.join("\n")
    );
}

#[test]
fn each_way_to_name_a_layer_is_read() {
    let named = "use crate::adapters::config;
use crate::{adapters::config, core};
use super::super::adapters;
crate::adapters::config::FILE";
    assert_eq!(lines_naming(named, OUTER_LAYER).len(), 4);
    let not_named = "/// Beside the adapters.
// adapters
let my_adapters = 1;
let adapters_left = 2;";
    assert_eq!(lines_naming(not_named, OUTER_LAYER), []);
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

fn lines_naming<'a>(source: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    source
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim()))
        .filter(|(_, line)| !line.starts_with("//"))
        .filter(|(_, line)| {
            line.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == name)
        })
        .collect()
}
