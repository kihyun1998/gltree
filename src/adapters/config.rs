//! The repo config: `.gltree.toml` at a consuming repo's root, saying it uses gltree and how.

use crate::core::check::{EveryParent, RootsOnly, StatePolicy};
use crate::core::scheme::{FrontMatter, RelationScheme};
use crate::tracker;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const FILE: &str = ".gltree.toml";
pub const SCHEMES: &[&str] = &["front-matter"];
pub const POLICIES: &[&str] = &["roots-only", "every-parent"];

/// Why the repo config was refused or could not be read; shown after the file's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{FILE}: {}", self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoConfig {
    pub root_label: String,
    pub relation_scheme: String,
    pub state_policy: String,
    /// The keys the repo's header may hold under `[extra]`, kept as written and given no meaning.
    pub extra_keys: Vec<String>,
    /// The repo's own words of the first-line format, beyond the ones `check` knows, so a body
    /// still opening with one is reported as `old-header`.
    pub old_head_keys: Vec<String>,
    /// The label prefixes `serve` shows as badges; gltree reads them and knows none by name.
    pub badges: Vec<Badge>,
    /// Whether the repo committed a config file, which is what lets gltree write to its tracker.
    pub present: bool,
}

/// A label prefix shown as a badge on a root, and on a child the detail is zoomed into, the label's
/// rest being its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Badge {
    pub prefix: String,
    pub name: String,
    /// An `[extra]` key whose value is shown beside the badge; one of `extra_keys`.
    pub extra: Option<String>,
    /// What to show for a closed item that carries no label with the prefix.
    pub missing: Option<String>,
    /// Whether the label's rest is the root's target version, by which `serve` groups the roots;
    /// at most one badge is the version axis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub version: bool,
    /// The target versions released, as the labels write them; only the version axis takes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub released: Vec<String>,
    /// The labels, whole, that mark a root closed as not done; `serve` groups a closed root carrying
    /// one and no version apart from the roots with no version, and `check` asks no version of it.
    /// Only the version axis takes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<String>,
    /// The label's rests that are priorities, from the most to the least urgent; a badge that has
    /// it is the priority axis, by which `serve` orders the roots to do. At most one badge has it,
    /// and not the version axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    root_label: Option<String>,
    relation_scheme: Option<String>,
    state_policy: Option<String>,
    extra_keys: Option<Vec<String>>,
    old_head_keys: Option<Vec<String>>,
    badges: Option<Vec<Badge>>,
}

impl RepoConfig {
    pub fn defaults() -> RepoConfig {
        RepoConfig {
            root_label: "SPEC".into(),
            relation_scheme: SCHEMES[0].into(),
            state_policy: POLICIES[0].into(),
            extra_keys: vec![],
            old_head_keys: vec![],
            badges: vec![],
            present: false,
        }
    }

    /// The config from the file's text, or the defaults when there is no file.
    pub fn parse(text: Option<&str>) -> Result<RepoConfig, Error> {
        let Some(text) = text else {
            return Ok(RepoConfig::defaults());
        };
        let f: File = toml::from_str(text).map_err(|e| Error(e.to_string()))?;
        let d = RepoConfig::defaults();
        let known = |what: &str, v: Option<String>, all: &[&str], default: String| match v {
            None => Ok(default),
            Some(v) if all.contains(&v.as_str()) => Ok(v),
            Some(v) => Err(Error(format!(
                "unknown {what} `{v}`; known: {}",
                all.join(", ")
            ))),
        };
        let extra_keys = f.extra_keys.unwrap_or_default();
        if let Some(bad) = extra_keys.iter().find(|k| !bare_key(k)) {
            return Err(Error(format!(
                "extra key `{bad}` must be a bare TOML key: letters, digits, `_` or `-`"
            )));
        }
        let badges = f.badges.unwrap_or_default();
        at_most_one(&badges, |b| b.version, "version = true", "version axis")?;
        at_most_one(&badges, |b| b.order.is_some(), "order", "priority axis")?;
        for b in &badges {
            if let Some(order) = &b.order {
                if b.version {
                    return Err(Error(format!(
                        "badge `{}` sets order but is the version axis, which has an order of its own; move order to another badge",
                        b.prefix
                    )));
                }
                if order.is_empty() {
                    return Err(Error(format!(
                        "badge `{}` lists no value in order; list its values from the most to the least urgent, or leave order out",
                        b.prefix
                    )));
                }
                if let Some((_, twice)) = order
                    .iter()
                    .enumerate()
                    .find(|(i, v)| order[..*i].contains(v))
                {
                    return Err(Error(format!(
                        "badge `{}` lists `{twice}` twice in order",
                        b.prefix
                    )));
                }
            }
            for (key, what, listed) in [
                ("released", "released versions", &b.released),
                ("dropped", "dropped labels", &b.dropped),
            ] {
                if !b.version && !listed.is_empty() {
                    return Err(Error(format!(
                        "badge `{}` lists {what} but is not the version axis; set version = true on it, or move {key} to the badge that is",
                        b.prefix
                    )));
                }
            }
            if b.prefix.is_empty() {
                return Err(Error("a badge's prefix must not be empty".into()));
            }
            if let Some(key) = &b.extra
                && !extra_keys.contains(key)
            {
                return Err(Error(format!(
                    "badge `{}` names extra key `{key}`, which extra_keys does not declare",
                    b.prefix
                )));
            }
        }
        Ok(RepoConfig {
            root_label: f.root_label.unwrap_or(d.root_label),
            relation_scheme: known(
                "relation_scheme",
                f.relation_scheme,
                SCHEMES,
                d.relation_scheme,
            )?,
            state_policy: known("state_policy", f.state_policy, POLICIES, d.state_policy)?,
            extra_keys,
            old_head_keys: f.old_head_keys.unwrap_or_default(),
            badges,
            present: true,
        })
    }

    /// The scheme `relation_scheme` names; `parse` admits only the names in `SCHEMES`.
    pub fn scheme(&self) -> Box<dyn RelationScheme> {
        Box::new(FrontMatter)
    }

    /// The policy `state_policy` names; `parse` admits only the names in `POLICIES`.
    pub fn policy(&self) -> Box<dyn StatePolicy> {
        match self.state_policy.as_str() {
            "every-parent" => Box::new(EveryParent),
            _ => Box::new(RootsOnly),
        }
    }

    /// The badge that is the version axis; `parse` admits at most one.
    pub fn version_axis(&self) -> Option<&Badge> {
        self.badges.iter().find(|b| b.version)
    }

    /// The prefix and the values in order of the badge that is the priority axis; `parse` admits at
    /// most one.
    pub fn priority_axis(&self) -> Option<(&str, &[String])> {
        self.badges
            .iter()
            .find_map(|b| Some((b.prefix.as_str(), b.order.as_deref()?)))
    }

    /// Refuses a write in a repo that has not committed a config file.
    pub fn require_opt_in(&self) -> Result<(), tracker::Error> {
        if self.present {
            return Ok(());
        }
        Err(tracker::Error::Refused(format!(
            "this repo has no {FILE}; gltree writes only to a tracker whose repo commits one"
        )))
    }

    /// The config of the clone `dir` is in; the defaults outside a clone.
    pub fn of_clone(dir: &Path) -> Result<RepoConfig, Error> {
        let Some(root) = toplevel(dir) else {
            return RepoConfig::parse(None);
        };
        match std::fs::read_to_string(root.join(FILE)) {
            Ok(text) => RepoConfig::parse(Some(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => RepoConfig::parse(None),
            Err(e) => Err(Error(e.to_string())),
        }
    }
}

fn at_most_one(
    badges: &[Badge],
    is_axis: fn(&Badge) -> bool,
    set: &str,
    axis: &str,
) -> Result<(), Error> {
    let axes: Vec<&str> = badges
        .iter()
        .filter(|b| is_axis(b))
        .map(|b| b.prefix.as_str())
        .collect();
    if axes.len() > 1 {
        return Err(Error(format!(
            "badges `{}` all set {set}; only one badge may be the {axis}",
            axes.join("`, `")
        )));
    }
    Ok(())
}

fn bare_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub(crate) fn toplevel(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_means_the_defaults_and_no_writing() {
        let c = RepoConfig::parse(None).unwrap();
        assert_eq!(c, RepoConfig::defaults());
        assert!(!c.present);
    }

    #[test]
    fn an_empty_file_opts_in_with_the_defaults() {
        let c = RepoConfig::parse(Some("")).unwrap();
        assert!(c.present);
        assert_eq!(
            (
                c.root_label.as_str(),
                c.relation_scheme.as_str(),
                c.state_policy.as_str()
            ),
            ("SPEC", "front-matter", "roots-only")
        );
        assert!(c.extra_keys.is_empty());
    }

    #[test]
    fn each_value_can_be_set() {
        let c = RepoConfig::parse(Some(
            "root_label = \"PRD\"\nrelation_scheme = \"front-matter\"\nstate_policy = \"roots-only\"\nextra_keys = [\"marker\", \"x-y_2\"]\nold_head_keys = [\"Origin\"]\n",
        ))
        .unwrap();
        assert_eq!(c.root_label, "PRD");
        assert_eq!(c.extra_keys, ["marker", "x-y_2"]);
        assert_eq!(c.old_head_keys, ["Origin"]);
    }

    #[test]
    fn an_extra_key_must_be_a_bare_toml_key() {
        for bad in ["", "a b", "a.b", "출처"] {
            let text = format!("extra_keys = [\"{bad}\"]");
            assert!(RepoConfig::parse(Some(&text)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_first_line_settings_are_gone() {
        for old in [
            "relation_scheme = \"parent-line\"",
            "origin_word = \"From\"",
            "links = \"shared\"",
        ] {
            assert!(RepoConfig::parse(Some(old)).is_err(), "{old}");
        }
    }

    #[test]
    fn an_unknown_scheme_or_policy_names_the_known_ones() {
        let e = RepoConfig::parse(Some("relation_scheme = \"hierarchy\""))
            .unwrap_err()
            .to_string();
        assert!(e.contains("hierarchy") && e.contains("front-matter"), "{e}");
        let e = RepoConfig::parse(Some("state_policy = \"leaf-only\""))
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("leaf-only") && e.contains("roots-only") && e.contains("every-parent"),
            "{e}"
        );
    }

    #[test]
    fn every_parent_reaches_the_policy_itself() {
        let c = RepoConfig::parse(Some("state_policy = \"every-parent\"")).unwrap();
        use crate::core::check::Family;
        use crate::core::item::{Item, State};
        let parent = Item::new(2, State::Closed, "t2", "+++\nparent = 1\n+++\n");
        let child = Item::new(3, State::Open, "t3", "+++\nparent = 2\n+++\n");
        let kids = [&child];
        let family = Family {
            is_root: false,
            children: &kids,
            descendants: &kids,
        };
        assert!(c.policy().judge(&parent, &family).is_some());
        assert!(
            RepoConfig::defaults()
                .policy()
                .judge(&parent, &family)
                .is_none()
        );
    }

    #[test]
    fn badges_are_read_with_their_optional_parts() {
        let c = RepoConfig::parse(Some(
            "extra_keys = [\"marker\"]\n\n[[badges]]\nprefix = \"reg::\"\nname = \"Registration\"\nextra = \"marker\"\nmissing = \"undecided\"\n\n[[badges]]\nprefix = \"area::\"\nname = \"Area\"\n",
        ))
        .unwrap();
        assert_eq!(
            c.badges,
            [
                Badge {
                    prefix: "reg::".into(),
                    name: "Registration".into(),
                    extra: Some("marker".into()),
                    missing: Some("undecided".into()),
                    ..Badge::default()
                },
                Badge {
                    prefix: "area::".into(),
                    name: "Area".into(),
                    extra: None,
                    missing: None,
                    ..Badge::default()
                },
            ]
        );
        assert!(RepoConfig::defaults().badges.is_empty());
    }

    #[test]
    fn a_badge_naming_an_undeclared_extra_key_is_refused() {
        let e = RepoConfig::parse(Some(
            "extra_keys = [\"marker\"]\n[[badges]]\nprefix = \"reg::\"\nname = \"R\"\nextra = \"other\"\n",
        ))
        .unwrap_err()
        .to_string();
        assert!(e.contains("other") && e.contains("extra_keys"), "{e}");
    }

    #[test]
    fn the_version_axis_names_the_labels_of_dropped_roots() {
        let c = RepoConfig::parse(Some(
            "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\ndropped = [\"wontfix\", \"duplicate\"]\n",
        ))
        .unwrap();
        let badge = serde_json::to_value(&c.badges[0]).unwrap();
        assert_eq!(
            badge["dropped"],
            serde_json::json!(["wontfix", "duplicate"])
        );
    }

    #[test]
    fn dropped_labels_off_the_version_axis_are_refused() {
        let e = RepoConfig::parse(Some(
            "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\n\n[[badges]]\nprefix = \"area::\"\nname = \"Area\"\ndropped = [\"wontfix\"]\n",
        ))
        .unwrap_err()
        .to_string();
        assert_eq!(
            e,
            ".gltree.toml: badge `area::` lists dropped labels but is not the version axis; set version = true on it, or move dropped to the badge that is"
        );
    }

    #[test]
    fn an_axis_without_dropped_labels_leaves_the_key_out_of_its_json() {
        let c = RepoConfig::parse(Some(
            "[[badges]]\nprefix = \"target::\"\nname = \"Target\"\nversion = true\n",
        ))
        .unwrap();
        let badge = serde_json::to_value(&c.badges[0]).unwrap();
        assert_eq!(badge.get("dropped"), None, "{badge}");
    }

    #[test]
    fn a_badge_needs_a_prefix_and_a_name_and_takes_no_other_key() {
        for bad in [
            "[[badges]]\nname = \"R\"\n",
            "[[badges]]\nprefix = \"reg::\"\n",
            "[[badges]]\nprefix = \"\"\nname = \"R\"\n",
            "[[badges]]\nprefix = \"reg::\"\nname = \"R\"\ncolour = \"red\"\n",
        ] {
            assert!(RepoConfig::parse(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_unknown_key_or_broken_toml_is_an_error() {
        assert!(RepoConfig::parse(Some("root_lable = \"SPEC\"")).is_err());
        assert!(RepoConfig::parse(Some("root_label = ")).is_err());
    }
}
