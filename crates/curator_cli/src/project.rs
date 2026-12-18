//! The project around the files: every `tsconfig.json` / `jsconfig.json` (path aliases, scoped to its
//! folder) and every `package.json` (workspace name → folder, entry files, framework route folders).
//! Used to resolve imports across a monorepo and to know which files are loaded by name.

use std::collections::BTreeSet;
use std::path::Path;

use curator_core::config::{tsconfig_base_url, tsconfig_path_targets};
use curator_core::map::resolve;
use ignore::WalkBuilder;
use serde_json::Value;

struct Package {
    name: Option<String>,
    /// Folder, project-relative (`""` for the root).
    dir: String,
    /// `main`, `module`, `types`, `source`, `bin` and `exports` targets, project-relative, as written.
    entries: Vec<String>,
    /// `exports` subpaths: (`./button`, target).
    subpaths: Vec<(String, String)>,
    /// Route folders when the package uses Next.js or Expo Router.
    routes: Vec<String>,
}

/// (folder, aliases, `baseUrl` folder) of one tsconfig.
type TsConfig = (String, Vec<(String, String)>, Option<String>);

pub struct Project {
    /// Per tsconfig, deepest first.
    tsconfigs: Vec<TsConfig>,
    packages: Vec<Package>,
}

fn join(dir: &str, rel: &str) -> String {
    let rel = rel.trim_start_matches("./");
    if dir.is_empty() {
        rel.to_owned()
    } else {
        format!("{dir}/{rel}")
    }
}

/// Strings of an `exports` value: a path, or the leaves of a condition object.
fn export_targets(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Object(o) => o.values().for_each(|v| export_targets(v, out)),
        Value::Array(a) => a.iter().for_each(|v| export_targets(v, out)),
        _ => {}
    }
}

impl Project {
    pub fn load(top: &Path) -> Project {
        let mut tsconfigs = Vec::new();
        let mut packages = Vec::new();
        let walker = WalkBuilder::new(top)
            .require_git(false)
            .filter_entry(|e| e.file_name() != "node_modules")
            .build();
        for entry in walker.flatten() {
            let name = entry.file_name().to_string_lossy();
            if !matches!(name.as_ref(), "tsconfig.json" | "jsconfig.json" | "package.json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let dir = entry
                .path()
                .parent()
                .and_then(|d| d.strip_prefix(top).ok())
                .map(|d| d.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if name != "package.json" {
                let aliases: Vec<(String, String)> = tsconfig_path_targets(&text)
                    .into_iter()
                    .map(|(prefix, target)| (prefix, join(&dir, &target)))
                    .collect();
                let base = tsconfig_base_url(&text).map(|b| join(&dir, &b));
                if !aliases.is_empty() || base.is_some() {
                    tsconfigs.push((dir, aliases, base));
                }
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let mut entries = Vec::new();
            for key in [
                "main",
                "module",
                "types",
                "typings",
                "source",
                "react-native",
                "browser",
            ] {
                if let Some(s) = v.get(key).and_then(Value::as_str) {
                    entries.push(join(&dir, s));
                }
            }
            match v.get("bin") {
                Some(Value::String(s)) => entries.push(join(&dir, s)),
                Some(Value::Object(o)) => {
                    entries.extend(o.values().filter_map(Value::as_str).map(|s| join(&dir, s)))
                }
                _ => {}
            }
            let mut subpaths = Vec::new();
            if let Some(exports) = v.get("exports") {
                let mut all = Vec::new();
                export_targets(exports, &mut all);
                entries.extend(all.iter().map(|s| join(&dir, s)));
                if let Some(o) = exports.as_object() {
                    for (k, t) in o {
                        if k.starts_with("./") && k != "." {
                            let mut ts = Vec::new();
                            export_targets(t, &mut ts);
                            if let Some(first) = ts.first() {
                                subpaths.push((k.clone(), join(&dir, first)));
                            }
                        }
                    }
                }
            }
            // A package's own index files: the build may point `main` at `dist/`.
            for i in ["index", "src/index"] {
                entries.push(join(&dir, i));
            }
            let has = |dep: &str| {
                ["dependencies", "devDependencies", "peerDependencies"]
                    .iter()
                    .any(|k| v.get(k).and_then(|d| d.get(dep)).is_some())
            };
            let mut routes = Vec::new();
            if has("next") {
                for r in ["app", "pages", "src/app", "src/pages"] {
                    routes.push(join(&dir, r) + "/");
                }
            }
            if has("expo-router") {
                for r in ["app", "src/app"] {
                    routes.push(join(&dir, r) + "/");
                }
            }
            packages.push(Package {
                name: v.get("name").and_then(Value::as_str).map(str::to_owned),
                dir,
                entries,
                subpaths,
                routes,
            });
        }
        // Deepest folder first, so the nearest tsconfig wins.
        tsconfigs.sort_by_key(|(d, _, _)| std::cmp::Reverse(d.len()));
        Project { tsconfigs, packages }
    }

    /// Project files an import points to: relative, tsconfig aliases of the nearest tsconfig, then
    /// workspace packages by name.
    pub fn resolve(&self, from: &str, spec: &str, files: &BTreeSet<String>) -> Vec<String> {
        if spec.starts_with('.') {
            return resolve(from, spec, files, &[]);
        }
        let inside = |dir: &str| dir.is_empty() || from.starts_with(&format!("{dir}/"));
        if let Some((_, aliases, base)) = self.tsconfigs.iter().find(|(d, _, _)| inside(d)) {
            let found = resolve(from, spec, files, aliases);
            if !found.is_empty() {
                return found;
            }
            // `baseUrl`: bare specifiers also resolve from that folder (`tests/utils/resource`).
            if let Some(base) = base {
                let found = resolve(from, spec, files, &[(spec.to_owned(), join(base, spec))]);
                if !found.is_empty() {
                    return found;
                }
            }
        }
        let Some(pkg_name) = curator_core::unused::package_of(spec) else {
            return vec![];
        };
        let Some(pkg) = self.packages.iter().find(|p| p.name.as_deref() == Some(pkg_name)) else {
            return vec![];
        };
        let sub = &spec[pkg_name.len()..];
        let candidates: Vec<String> = if sub.is_empty() {
            pkg.entries.clone()
        } else {
            let key = format!(".{sub}");
            pkg.subpaths
                .iter()
                .filter(|(k, _)| *k == key)
                .map(|(_, t)| t.clone())
                .chain(
                    ["src", "", "lib"]
                        .iter()
                        .map(|d| join(&join(&pkg.dir, d), &sub[1..])),
                )
                .collect()
        };
        for c in candidates {
            // An exact alias from the specifier to the candidate reuses the extension / index probing.
            let found = resolve(from, spec, files, &[(spec.to_owned(), strip_ext(&c))]);
            if !found.is_empty() {
                return found;
            }
        }
        vec![]
    }

    /// Files loaded by name: package entries, files in route folders.
    pub fn entry_files(&self, files: &BTreeSet<String>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for p in &self.packages {
            for e in &p.entries {
                out.extend(resolve("", "x", files, &[("x".to_owned(), strip_ext(e))]));
            }
            for f in files {
                if p.routes.iter().any(|r| f.starts_with(r.as_str()))
                    || (p.dir.is_empty() || f.starts_with(&format!("{}/", p.dir)))
                        && matches!(
                            f.rsplit('/').next().and_then(|n| n.split('.').next()),
                            Some("middleware" | "instrumentation")
                        )
                {
                    out.insert(f.clone());
                }
            }
        }
        out
    }
}

fn strip_ext(p: &str) -> String {
    for e in [".d.ts", ".tsx", ".ts", ".jsx", ".js", ".mjs", ".cjs"] {
        if let Some(s) = p.strip_suffix(e) {
            return s.to_owned();
        }
    }
    p.to_owned()
}
