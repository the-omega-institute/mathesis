//! Resolve a proof's library from public refs of the official repository.
//! Only immutable package revisions and the imported module names enter a plan.
use super::install::{self, Foundation, Profile};
use crate::{Result, git, sha};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const REPO: &str = "https://github.com/the-omega-institute/trureturing";
const OMEGA: &str = "https://github.com/the-omega-institute/omegamath";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub revision: String,
    pub modules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub omegamath_revision: Option<String>,
}

fn oid(s: &str) -> bool {
    sha(s) && !s.bytes().any(|byte| byte.is_ascii_uppercase())
}

fn module_root(name: &str) -> Result<&str> {
    let root = name.split('.').next().unwrap_or_default();
    if !matches!(root, "D5" | "Trureturing")
        || name.len() > 512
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
        if !oid(&self.revision) || self.omegamath_revision.as_deref().is_some_and(|s| !oid(s)) {
            return Err("the library requires immutable Git commits".into());
        }
        if self.modules.is_empty() {
            if self.omegamath_revision.is_some() {
                return Err("a Mathlib-only proof has no upstream package dependencies".into());
            }
            return install::profile(Profile::Mathlib);
        }
        if self.modules.windows(2).any(|w| w[0] >= w[1]) {
            return Err("the upstream module list must be sorted and unique".into());
        }
        let roots = self
            .modules
            .iter()
            .map(|s| module_root(s))
            .collect::<Result<BTreeSet<_>>>()?;
        let mut foundation = install::profile(Profile::Mathlib)?;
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
        for (name, url, rev, inherited) in [
            ("trureturing", REPO, Some(&self.revision), false),
            ("omegamath", OMEGA, self.omegamath_revision.as_ref(), true),
        ] {
            if let Some(rev) = rev {
                packages.push(json!({"name":name, "url":url, "rev":rev, "inputRev":rev, "type":"git",
                    "scope":"", "subDir":null, "configFile":"lakefile.toml", "manifestFile":"lake-manifest.json", "inherited":inherited}));
            }
        }
        let declaration = json!({"libraries":[{"package":"trureturing","roots":roots}]});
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

fn dependency_pins(upstream: &Value, foundation: &Foundation) -> Result<Option<String>> {
    let base: Value =
        serde_json::from_str(&foundation.files["lake-manifest.json"]).map_err(|e| e.to_string())?;
    let packages = upstream["packages"]
        .as_array()
        .ok_or("missing upstream Lake packages")?;
    let baseline = base["packages"]
        .as_array()
        .ok_or("missing checker Lake packages")?;
    let mut seen = BTreeSet::new();
    let mut omega = None;
    for dependency in packages {
        let name = dependency["name"]
            .as_str()
            .ok_or("invalid upstream Lake package")?;
        let url = dependency["url"]
            .as_str()
            .unwrap_or_default()
            .trim_end_matches(".git");
        let rev = dependency["rev"].as_str().unwrap_or_default();
        if !seen.insert(name)
            || dependency["type"] != "git"
            || !oid(rev)
            || !dependency["subDir"].is_null()
        {
            return Err(format!(
                "upstream package {name} has an incompatible Lake lock"
            ));
        }
        if name == "omegamath" && url == OMEGA && dependency["configFile"] == "lakefile.toml" {
            omega = Some(rev.to_owned());
        } else if !baseline.iter().any(|p| {
            p["name"] == name
                && p["rev"] == rev
                && p["url"]
                    .as_str()
                    .is_some_and(|v| v.trim_end_matches(".git") == url)
        }) {
            return Err(format!(
                "upstream package {name} at {rev} is incompatible with the admitted Lean/Mathlib foundation"
            ));
        }
    }
    if !seen.contains("mathlib") {
        return Err("upstream lock lacks the admitted Mathlib".into());
    }
    Ok(omega)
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
            omegamath_revision: None,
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
    let selection = Selection {
        revision,
        modules: modules.to_vec(),
        omegamath_revision: dependency_pins(&manifest, &foundation)?,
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
    fn only_needed_library_modules_and_compatible_pins_enter_the_foundation() {
        let mut selected = Selection {
            revision: A.into(),
            modules: vec!["D5.Lemma".into()],
            omegamath_revision: Some(B.into()),
        };
        let fixed = selected.foundation().unwrap();
        let manifest: Value = serde_json::from_str(&fixed.files["lake-manifest.json"]).unwrap();
        let lib = &fixed.environment.libraries[0];
        assert_eq!(lib.revision, A);
        assert_eq!(lib.roots, ["D5"]);
        assert_eq!(fixed.files["library-module.txt"], "D5.Lemma\n");
        assert!(
            manifest["packages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == "omegamath" && p["rev"] == B && p["url"] == OMEGA)
        );
        selected.modules[0] = "D5/../Target".into();
        assert!(selected.foundation().is_err());

        let base = install::profile(Profile::Mathlib).unwrap();
        let mut dependencies: Value =
            serde_json::from_str(&base.files["lake-manifest.json"]).unwrap();
        assert_eq!(dependency_pins(&dependencies, &base).unwrap(), None);
        dependencies["packages"].as_array_mut().unwrap()[0]["rev"] = json!(B);
        assert!(dependency_pins(&dependencies, &base).is_err());
    }
}
