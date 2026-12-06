//! Resolve a proof's library from public refs of the official repository.
//! Only immutable package revisions and the imported module names enter a plan.
use super::install::{self, Foundation, Profile};
use crate::{Result, git, sha};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[path = "upstream_modules.rs"]
mod upstream_modules;
#[path = "upstream_packages.rs"]
mod upstream_packages;
pub use upstream_packages::Package;

const REPO: &str = "https://github.com/the-omega-institute/trureturing";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub revision: String,
    pub modules: Vec<String>,
    pub packages: Vec<Package>,
    pub module_packages: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_config_file: Option<String>,
}

fn oid(s: &str) -> bool {
    sha(s) && !s.bytes().any(|byte| byte.is_ascii_uppercase())
}

fn module_root(name: &str) -> Result<&str> {
    let root = name.split('.').next().unwrap_or_default();
    if name.len() > 512
        || !name.split('.').all(|part| {
            part.chars()
                .next()
                .is_some_and(|c| c == '_' || c.is_alphabetic())
                && part
                    .chars()
                    .all(|c| c == '_' || c == '\'' || c.is_alphanumeric())
        })
    {
        return Err(format!("invalid trureturing module: {name}"));
    }
    Ok(root)
}

impl Selection {
    pub(super) fn foundation(&self) -> Result<Foundation> {
        if !oid(&self.revision) {
            return Err("the proof requires an immutable upstream commit".into());
        }
        let mut foundation = install::profile(Profile::Mathlib)?;
        if self.modules.is_empty() {
            if !self.packages.is_empty()
                || !self.module_packages.is_empty()
                || self.root_config_file.is_some()
            {
                return Err("an upstream pin without imports must not add packages".into());
            }
            return Ok(foundation);
        }
        if self.modules.windows(2).any(|w| w[0] >= w[1])
            || self.packages.windows(2).any(|w| w[0].name >= w[1].name)
        {
            return Err("the upstream inputs must be sorted and unique".into());
        }
        let root = Package::root(
            &self.revision,
            self.root_config_file
                .as_deref()
                .ok_or("missing upstream Lake configuration")?,
        );
        root.validate()?;
        let mut available = BTreeSet::from([root.name.as_str()]);
        for p in &self.packages {
            p.validate()?;
            if !available.insert(&p.name) {
                return Err("duplicate Lake dependency".into());
            }
        }
        let declaration =
            upstream_packages::library_roots(&self.modules, &self.module_packages, &available)?;
        let lakefile = foundation
            .files
            .get_mut("lakefile.toml")
            .ok_or("missing Lake file")?;
        lakefile.push_str(&format!(
            "\n[[require]]\nname = \"trureturing\"\ngit = \"{REPO}\"\nrev = \"{}\"\n",
            self.revision
        ));
        let mut manifest: Value = serde_json::from_str(&foundation.files["lake-manifest.json"])
            .map_err(|e| e.to_string())?;
        let packages = manifest["packages"]
            .as_array_mut()
            .ok_or("missing pinned Lake packages")?;
        for p in std::iter::once(&root).chain(&self.packages) {
            if let Some(base) = packages.iter().find(|row| row["name"] == p.name) {
                if base["rev"] != p.revision
                    || base["url"].as_str().is_none_or(|url| {
                        url.trim_end_matches(".git") != p.url.trim_end_matches(".git")
                    })
                    || base["subDir"].as_str().unwrap_or("") != p.sub_dir
                    || base["configFile"] != p.config_file
                {
                    return Err(format!("{} conflicts with the admitted foundation", p.name));
                }
            } else {
                packages.push(p.lake_entry(p.name != root.name));
            }
        }
        let declaration = format!("{declaration}\n");
        foundation.environment.libraries =
            mathesis_verifier::parse_libraries(declaration.as_bytes(), &manifest)?;
        foundation
            .files
            .insert("mathesis-libraries.json".into(), declaration);
        foundation.files.insert(
            "lake-manifest.json".into(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
            ),
        );
        foundation.files.insert(
            "library-module.txt".into(),
            format!("{}\n", self.modules.join("\n")),
        );
        Ok(foundation)
    }
}

// Resolve branches and peeled tags from advertised public refs. A raw SHA from
// GitHub's shared fork object pool needs proof of membership in official history.
fn named_ref(
    run: &impl Fn(&[&str], usize) -> Result<Vec<u8>>,
    selector: &str,
) -> Result<(String, String)> {
    let names = if selector.starts_with("refs/heads/") || selector.starts_with("refs/tags/") {
        vec![selector.to_owned()]
    } else {
        vec![
            format!("refs/heads/{selector}"),
            format!("refs/tags/{selector}"),
        ]
    };
    let mut args = vec!["ls-remote", "origin"];
    let peeled: Vec<_> = names.iter().map(|name| format!("{name}^{{}}")).collect();
    args.extend(names.iter().chain(&peeled).map(String::as_str));
    let output = run(&args, 65536)?;
    let output = std::str::from_utf8(&output).map_err(|_| "invalid Git ref response")?;
    let refs: std::collections::BTreeMap<_, _> = output
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(sha, name)| (name, sha)))
        .collect();
    let mut found = names.iter().filter(|name| refs.contains_key(name.as_str()));
    let name = found
        .next()
        .ok_or("official trureturing branch or tag not found")?;
    if found.next().is_some() {
        return Err("ambiguous trureturing ref: specify refs/heads/ or refs/tags/".into());
    }
    let commit = refs
        .get(format!("{name}^{{}}").as_str())
        .unwrap_or(&refs[name.as_str()]);
    if !oid(commit) {
        return Err("invalid official ref identity".into());
    }
    Ok((name.clone(), (*commit).to_owned()))
}

fn fetch_source(
    run: &impl Fn(&[&str], usize) -> Result<Vec<u8>>,
    selector: &str,
    previous: Option<&str>,
    read_files: bool,
) -> Result<String> {
    if selector.is_empty()
        || selector.len() > 1024
        || selector.chars().any(|c| c.is_control())
        || previous.is_some_and(|s| !oid(s))
    {
        return Err("invalid trureturing ref or precheck revision".into());
    }
    run(&["init", "--bare", "--quiet"], 4096)?;
    run(&["remote", "add", "origin", REPO], 4096)?;
    run(&["config", "remote.origin.promisor", "true"], 4096)?;
    run(
        &["config", "remote.origin.partialclonefilter", "tree:0"],
        4096,
    )?;
    let (refname, tip) = if oid(selector) {
        if previous.is_some_and(|s| s != selector) {
            return Err("explicit trureturing revision differs from its precheck".into());
        }
        (None, selector.to_owned())
    } else {
        let (name, tip) = named_ref(run, selector)?;
        (Some(name), tip)
    };
    let chosen = previous.unwrap_or(&tip);
    if refname.is_some() && chosen == tip {
        // Branch refs point to commits. Tags may instead name a tree or blob.
        if !read_files
            && refname
                .as_deref()
                .is_some_and(|r| r.starts_with("refs/heads/"))
        {
            return Ok(chosen.to_owned());
        }
        run(
            &[
                "fetch",
                "--quiet",
                "--no-tags",
                "--depth=1",
                "--filter=tree:0",
                "origin",
                chosen,
            ],
            4096,
        )?;
    } else {
        let refs: Vec<String> = match refname {
            Some(name) => vec![format!("+{name}:refs/verify/source")],
            None => vec![
                "+refs/heads/*:refs/verify/heads/*".into(),
                "+refs/tags/*:refs/verify/tags/*".into(),
            ],
        };
        let mut args = vec!["fetch", "--quiet", "--no-tags", "--filter=tree:0", "origin"];
        args.extend(refs.iter().map(String::as_str));
        run(&args, 4096)?;
        let member = run(
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(objectname)",
                "--contains",
                chosen,
                "refs/verify",
            ],
            128,
        )
        .map_err(|_| "trureturing revision not reachable from the selected official refs")?;
        if member.is_empty() {
            return Err(
                "trureturing revision not reachable from the selected official refs".into(),
            );
        }
    }
    if run(&["cat-file", "-t", chosen], 64)?.as_slice() != b"commit\n" {
        return Err("the selected trureturing object is not a commit".into());
    }
    Ok(chosen.to_owned())
}

fn config_at(repo: &Path, revision: &str) -> Result<String> {
    let entries = git(
        repo,
        &[
            "ls-tree",
            "--name-only",
            revision,
            "--",
            "lakefile.lean",
            "lakefile.toml",
        ],
        256,
    )?;
    let paths = std::str::from_utf8(&entries).map_err(|_| "invalid Lake configuration")?;
    ["lakefile.lean", "lakefile.toml"]
        .into_iter()
        .find(|name| paths.lines().any(|p| p == *name))
        .map(str::to_owned)
        .ok_or_else(|| "trureturing revision has no Lake configuration".into())
}

fn module_owners(
    root_repo: &Path,
    root: &Package,
    packages: &[Package],
    modules: &[String],
) -> Result<BTreeMap<String, String>> {
    let other = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut checkouts = BTreeMap::new();
    let mut owners = BTreeMap::new();
    for pkg in std::iter::once(root).chain(packages) {
        let key = (
            pkg.url.trim_end_matches(".git").to_string(),
            pkg.revision.clone(),
        );
        let repo = if key.0 == REPO && key.1 == root.revision {
            root_repo
        } else {
            if !checkouts.contains_key(&key) {
                let dir = other.path().join(&pkg.name);
                std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
                git(&dir, &["init", "--quiet", "--bare"], 4096)?;
                git(&dir, &["remote", "add", "origin", &pkg.url], 4096)?;
                git(&dir, &["config", "remote.origin.promisor", "true"], 4096)?;
                git(
                    &dir,
                    &["config", "remote.origin.partialclonefilter", "blob:none"],
                    4096,
                )?;
                git(
                    &dir,
                    &[
                        "fetch",
                        "--quiet",
                        "--no-tags",
                        "--depth=1",
                        "--filter=blob:none",
                        "origin",
                        &pkg.revision,
                    ],
                    4096,
                )
                .map_err(|e| {
                    format!(
                        "could not read locked package {} at {}: {e}",
                        pkg.name, pkg.revision
                    )
                })?;
                checkouts.insert(key.clone(), dir);
            }
            checkouts[&key].as_path()
        };
        let excludes = packages
            .iter()
            .filter(|p| {
                p.url.trim_end_matches(".git") == key.0
                    && p.revision == key.1
                    && p.name != pkg.name
                    && !p.sub_dir.is_empty()
                    && (pkg.sub_dir.is_empty()
                        || p.sub_dir.starts_with(&format!("{}/", pkg.sub_dir)))
            })
            .map(|p| p.sub_dir.clone())
            .collect::<Vec<_>>();
        for name in upstream_modules::module_sources(
            repo,
            &pkg.revision,
            &pkg.sub_dir,
            &pkg.config_file,
            &excludes,
            modules,
        )? {
            if let Some(other) = owners.insert(name.clone(), pkg.name.clone()) {
                return Err(format!(
                    "module {name} resolves to both {other} and {}",
                    pkg.name
                ));
            }
        }
    }
    for module in modules {
        if !owners.contains_key(module) {
            return Err(format!(
                "no locked package provides {module} at trureturing {}",
                root.revision
            ));
        }
    }
    Ok(owners)
}

pub fn resolve(selector: &str, prechecked: Option<&str>, modules: &[String]) -> Result<Selection> {
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let repo = tmp.path();
    let revision = fetch_source(
        &|args, limit| git(repo, args, limit),
        selector,
        prechecked,
        !modules.is_empty(),
    )?;
    if modules.is_empty() {
        return Ok(Selection {
            revision,
            modules: Vec::new(),
            packages: vec![],
            module_packages: BTreeMap::new(),
            root_config_file: None,
        });
    }
    let foundation = install::profile(Profile::Mathlib)?;
    let toolchain = git(repo, &["show", &format!("{revision}:lean-toolchain")], 1024)?;
    if toolchain.trim_ascii() != foundation.environment.lean_toolchain.as_bytes() {
        return Err(format!(
            "trureturing {revision} requires a different Lean toolchain"
        ));
    }
    let manifest = git(
        repo,
        &["show", &format!("{revision}:lake-manifest.json")],
        1_048_576,
    )?;
    let manifest = serde_json::from_slice(&manifest).map_err(|e| e.to_string())?;
    let root_config_file = config_at(repo, &revision)?;
    let root = Package::root(&revision, &root_config_file);
    let base =
        serde_json::from_str(&foundation.files["lake-manifest.json"]).map_err(|e| e.to_string())?;
    let packages = upstream_packages::from_manifest(&manifest, &base, &root)?;
    let module_packages = module_owners(repo, &root, &packages, modules)?;
    let selection = Selection {
        revision,
        modules: modules.to_vec(),
        packages,
        module_packages,
        root_config_file: Some(root_config_file),
    };
    selection.foundation()?;
    Ok(selection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const A: &str = "1111111111111111111111111111111111111111";
    const B: &str = "2222222222222222222222222222222222222222";

    #[test]
    fn a_new_dev_submission_uses_the_new_tip_and_prechecked_work_keeps_its_commit() {
        let calls = RefCell::new(Vec::new());
        let run = |args: &[&str], _: usize| {
            calls.borrow_mut().push(args.join(" "));
            Ok(match args[0] {
                "ls-remote" => format!("{B}\trefs/heads/dev\n").into_bytes(),
                "for-each-ref" => format!("{B}\n").into_bytes(),
                "cat-file" => b"commit\n".to_vec(),
                _ => Vec::new(),
            })
        };
        assert_eq!(fetch_source(&run, "dev", None, false).unwrap(), B);
        assert!(!calls.borrow().iter().any(|call| call.starts_with("fetch ")));
        assert_eq!(fetch_source(&run, "dev", Some(A), true).unwrap(), A);
        assert!(
            calls
                .borrow()
                .iter()
                .any(|call| call.contains("--contains") && call.contains(A))
        );
        let unavailable = |args: &[&str], cap| {
            if args[0] == "for-each-ref" {
                Ok(Vec::new())
            } else {
                run(args, cap)
            }
        };
        assert!(fetch_source(&unavailable, "dev", Some(A), true).is_err());
        assert!(fetch_source(&unavailable, A, None, true).is_err());
    }

    #[test]
    fn tags_use_the_peeled_commit_and_an_explicit_sha_must_be_consistent() {
        let tags = |_: &[&str], _: usize| {
            Ok(format!("{A}\trefs/tags/v1\n{B}\trefs/tags/v1^{{}}\n").into_bytes())
        };
        assert_eq!(
            named_ref(&tags, "v1").unwrap(),
            ("refs/tags/v1".into(), B.into())
        );
        assert!(named_ref(&tags, "missing").is_err());
        let tree_tag = |args: &[&str], cap| {
            if args[0] == "cat-file" {
                Ok(b"tree\n".to_vec())
            } else {
                tags(args, cap)
            }
        };
        assert!(fetch_source(&tree_tag, "v1", None, false).is_err());
        assert!(fetch_source(&tags, A, Some(B), true).is_err());
    }

    #[test]
    fn module_owner_comes_from_the_selected_lake_lock() {
        let root = Package::root(A, "lakefile.toml");
        let base = install::profile(Profile::Mathlib).unwrap();
        let baseline: Value = serde_json::from_str(&base.files["lake-manifest.json"]).unwrap();
        let mut manifest = baseline.clone();
        let url = "https://github.com/example/new-library";
        manifest["packages"].as_array_mut().unwrap().push(serde_json::json!({"name":"newlib","url":url,"rev":B,"type":"git","configFile":"lakefile.toml"}));
        let packages = upstream_packages::from_manifest(&manifest, &baseline, &root).unwrap();
        let mut selected = Selection {
            revision: A.into(),
            modules: vec!["Another.Theorem".into()],
            packages,
            module_packages: BTreeMap::from([("Another.Theorem".into(), "newlib".into())]),
            root_config_file: Some("lakefile.toml".into()),
        };
        let f = selected.foundation().unwrap();
        assert_eq!(f.files["library-module.txt"], "Another.Theorem\n");
        assert_eq!(f.environment.libraries[0].name, "newlib");
        assert_eq!(f.environment.libraries[0].revision, B);
        selected.module_packages.clear();
        assert!(selected.foundation().is_err());
    }
}
