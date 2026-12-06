//! Materialize Lake's locked packages as immutable Git origins. In-repository
//! path packages share the commit of the repository that supplies their files.
use super::{REPO, Result, oid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    pub url: String,
    pub revision: String,
    pub sub_dir: String,
    pub config_file: String,
    pub manifest_file: String,
}

impl Package {
    pub fn root(revision: &str, config: &str) -> Self {
        Self {
            name: "trureturing".into(),
            url: REPO.into(),
            revision: revision.into(),
            sub_dir: String::new(),
            config_file: config.into(),
            manifest_file: "lake-manifest.json".into(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        let name = &self.name;
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || !oid(&self.revision)
        {
            return Err(format!("invalid locked Lake package {name}"));
        }
        let parsed = self
            .url
            .strip_prefix("https://")
            .ok_or("a public HTTPS Git origin is required")?;
        let (host, path) = parsed
            .split_once('/')
            .ok_or("missing upstream repository path")?;
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            || !relative(path)
            || self
                .url
                .bytes()
                .any(|c| c.is_ascii_whitespace() || c.is_ascii_control() || b"@?#%\\".contains(&c))
            || !self.sub_dir.is_empty() && !relative(&self.sub_dir)
            || !relative(&self.config_file)
            || !relative(&self.manifest_file)
        {
            return Err(format!("invalid locked source for {name}"));
        }
        Ok(())
    }

    pub fn lake_entry(&self, inherited: bool) -> Value {
        json!({"name":self.name,"url":self.url,"rev":self.revision,"inputRev":self.revision,"type":"git","scope":"",
            "subDir":(!self.sub_dir.is_empty()).then_some(&self.sub_dir),"configFile":self.config_file,"manifestFile":self.manifest_file,"inherited":inherited})
    }
}

fn relative(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('\\')
        && !s.chars().any(char::is_control)
        && s.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

fn string<'a>(row: &'a Value, key: &str) -> Result<&'a str> {
    row[key]
        .as_str()
        .ok_or_else(|| format!("Lake lock has no {key}"))
}

pub fn from_manifest(upstream: &Value, base: &Value, root: &Package) -> Result<Vec<Package>> {
    let rows = upstream["packages"]
        .as_array()
        .ok_or("missing upstream Lake packages")?;
    let baseline = base["packages"]
        .as_array()
        .ok_or("missing checker Lake packages")?;
    let package_dir = upstream["packagesDir"]
        .as_str()
        .unwrap_or(".lake/packages")
        .trim_start_matches("./");
    let mut packages = BTreeMap::new();
    let mut paths = BTreeMap::new();
    for row in rows {
        let name = string(row, "name")?.to_owned();
        if name == root.name || packages.contains_key(&name) || paths.contains_key(&name) {
            return Err(format!("duplicate upstream package {name}"));
        }
        if row["type"] == "path" {
            paths.insert(name, row);
            continue;
        }
        if row["type"] != "git" {
            return Err(format!("unresolved Lake dependency {name}"));
        }
        let sub_dir = match row.get("subDir") {
            Some(Value::String(s)) => s.clone(),
            None | Some(Value::Null) => String::new(),
            _ => return Err("invalid git subDir".into()),
        };
        let package = Package {
            name: name.clone(),
            url: string(row, "url")?.to_owned(),
            revision: string(row, "rev")?.to_owned(),
            sub_dir,
            config_file: string(row, "configFile")?.into(),
            manifest_file: row["manifestFile"]
                .as_str()
                .unwrap_or("lake-manifest.json")
                .into(),
        };
        package.validate()?;
        packages.insert(name, package);
    }
    // An inherited path dependency may be inside another locked checkout.
    // Resolve it relative to that checkout, never relative to the runner.
    while !paths.is_empty() {
        let before = paths.len();
        for (name, row) in paths.clone() {
            let dir = string(row, "dir")?.trim_start_matches("./");
            if !relative(dir) {
                return Err(format!(
                    "Lake path package {name} escapes its immutable source"
                ));
            }
            let mut parent = root;
            let mut suffix = dir;
            if let Some(rest) = dir.strip_prefix(&format!("{package_dir}/")) {
                let (owner, path) = rest.split_once('/').unwrap_or((rest, ""));
                let Some(p) = packages.get(owner) else {
                    continue;
                };
                parent = p;
                suffix = path;
            }
            let sub_dir = [parent.sub_dir.as_str(), suffix]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("/");
            let package = Package {
                name: name.clone(),
                url: parent.url.clone(),
                revision: parent.revision.clone(),
                sub_dir,
                config_file: string(row, "configFile")?.into(),
                manifest_file: row["manifestFile"]
                    .as_str()
                    .unwrap_or("lake-manifest.json")
                    .into(),
            };
            package.validate()?;
            packages.insert(name.clone(), package);
            paths.remove(&name);
        }
        if paths.len() == before {
            return Err("Lake path dependency has no pinned parent package".into());
        }
    }
    for pin in baseline {
        let name = string(pin, "name")?;
        if let Some(p) = packages.get(name) {
            if pin["rev"] != p.revision
                || string(pin, "url")?.trim_end_matches(".git") != p.url.trim_end_matches(".git")
                || pin["subDir"].as_str().unwrap_or("") != p.sub_dir
                || pin["configFile"] != p.config_file
            {
                return Err(format!(
                    "upstream {name} at {} conflicts with the admitted Lean/Mathlib foundation",
                    p.revision
                ));
            }
        } else if name == "mathlib" {
            return Err("upstream lock lacks the admitted Mathlib".into());
        }
    }
    Ok(packages.into_values().collect())
}

pub fn library_roots(
    modules: &[String],
    owners: &BTreeMap<String, String>,
    available: &BTreeSet<&str>,
) -> Result<Value> {
    if owners.len() != modules.len() {
        return Err("the plan must identify the owner of each library import".into());
    }
    let mut libraries: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for module in modules {
        let root = super::module_root(module)?;
        let owner = owners
            .get(module)
            .ok_or("upstream module has no locked owner")?;
        if !available.contains(owner.as_str()) {
            return Err(format!("unknown package for {module}"));
        }
        libraries.entry(owner.as_str()).or_default().insert(root);
    }
    Ok(
        json!({"inspect_dependencies":true,"libraries":libraries.into_iter().map(|(package,roots)|json!({"package":package,"roots":roots})).collect::<Vec<_>>()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_path_packages_use_the_pinned_repository_and_directory() {
        let sha = "1111111111111111111111111111111111111111";
        let root = Package::root(sha, "lakefile.toml");
        let manifest = json!({"packages":[
            {"type":"path", "name":"vendor", "dir":"./.lake/packages/other/libs/vendor",
             "configFile":"lakefile.lean"},
            {"type":"git", "name":"other","url":"https://github.com/example/other",
             "rev":sha,"configFile":"lakefile.toml"},
            {"type":"path","name":"local","dir":"lib/local","configFile":"lakefile.toml"}
        ]});
        let packages = from_manifest(&manifest, &json!({"packages":[]}), &root).unwrap();
        let local = &packages[0];
        assert_eq!((&local.name, &local.url), (&"local".to_string(), &root.url));
        assert_eq!(local.sub_dir, "lib/local");
        let vendor = &packages[2];
        assert_eq!(vendor.url, "https://github.com/example/other");
        assert_eq!(vendor.sub_dir, "libs/vendor");
        assert_eq!(vendor.lake_entry(true)["subDir"], "libs/vendor");
        assert_eq!(vendor.revision, sha);
    }
}
