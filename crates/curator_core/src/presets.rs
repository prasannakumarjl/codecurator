//! Shared presets (`"preset"`) and community packs (`"packs"`), DESIGN §6.2.
//!
//! - A **preset** is a whole configuration shared between projects: a path (`./config/curator.json`) or an
//!   installed npm package (`@acme/curator-config`: its `curator.config.json`, `.curatorrc(.json)`,
//!   `curator-preset.json` or `package.json#curator`). Presets merge first, in order; the file's own
//!   settings go over them. `ignore` and `overrides` lists are joined (preset entries first). A preset may
//!   name presets and packs of its own. Built-in names (`react-native`, `next`, …) are accepted and change
//!   nothing: those stacks are detected from the code.
//! - A **pack** adds knowledge about a library: hooks per section, lazy callbacks, alias patterns. A path or
//!   an installed package (`curator-pack.json` or `package.json#curatorPack`). Its lists are *added* to the
//!   configuration's, so a project listing its own hooks keeps the pack's too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::sections::Section;

/// Stacks Curator detects by itself; naming one as a preset is allowed and changes nothing.
pub const BUILT_IN: &[&str] = &[
    "react",
    "react-native",
    "expo",
    "next",
    "remix",
    "react-redux",
    "redux-toolkit",
    "zustand",
    "react-query",
    "jest",
    "vitest",
    "storybook",
    "vue",
    "svelte",
    "angular",
    "flutter",
    "swiftui",
    "compose",
];

const PRESET_FILES: &[&str] = &[
    "curator.config.json",
    ".curatorrc.json",
    ".curatorrc",
    "curator-preset.json",
];
const PACK_FILES: &[&str] = &["curator-pack.json"];
const MAX_DEPTH: usize = 10;

/// A configuration with its presets merged in, and the additions of every pack it names (directly or
/// through presets).
pub(crate) struct Expanded {
    pub config: Map<String, Value>,
    pub additions: Vec<Value>,
}

/// Expand `"preset"` and `"packs"` of the configuration object `config` read from `path`.
pub(crate) fn expand(path: &Path, config: Map<String, Value>) -> Result<Expanded, String> {
    let mut chain = BTreeSet::new();
    chain.insert(canonical(path));
    expand_in(path, config, &mut chain)
}

fn expand_in(
    path: &Path,
    mut config: Map<String, Value>,
    chain: &mut BTreeSet<PathBuf>,
) -> Result<Expanded, String> {
    let at = path.display().to_string();
    let dir = path.parent().unwrap_or(Path::new("."));
    let presets = names(config.remove("preset"), &format!("{at}: preset"))?;
    let packs = names(config.remove("packs"), &format!("{at}: packs"))?;
    let mut merged = Map::new();
    let mut additions = Vec::new();
    for name in presets {
        if BUILT_IN.contains(&name.as_str()) {
            continue;
        }
        if chain.len() > MAX_DEPTH {
            return Err(format!(
                "{at}: preset `{name}`: presets nested more than {MAX_DEPTH} deep"
            ));
        }
        let (file, value) = find(dir, &name, PRESET_FILES, "curator", "preset")
            .map_err(|e| format!("{at}: preset `{name}`: {e}"))?;
        let key = canonical(&file);
        if !chain.insert(key.clone()) {
            return Err(format!(
                "{at}: preset `{name}`: {} names itself through its presets",
                file.display()
            ));
        }
        let obj = match value {
            Value::Object(o) => o,
            _ => return Err(format!("{}: a preset must be an object", file.display())),
        };
        let sub = expand_in(&file, obj, chain)?;
        chain.remove(&key);
        join(&mut merged, sub.config);
        additions.extend(sub.additions);
    }
    for name in packs {
        let (file, value) = find(dir, &name, PACK_FILES, "curatorPack", "pack")
            .map_err(|e| format!("{at}: pack `{name}`: {e}"))?;
        additions.push(pack_additions(&file, value)?);
    }
    join(&mut merged, config);
    Ok(Expanded {
        config: merged,
        additions,
    })
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn names(v: Option<Value>, context: &str) -> Result<Vec<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::String(s)) => Ok(vec![s]),
        Some(Value::Array(items)) => items
            .into_iter()
            .map(|i| match i {
                Value::String(s) => Ok(s),
                _ => Err(format!("{context}: expected names")),
            })
            .collect(),
        Some(_) => Err(format!("{context}: expected a name or a list of names")),
    }
}

/// `over` on top of `base`: `ignore` and `overrides` lists joined, objects merged, anything else replaced.
fn join(base: &mut Map<String, Value>, over: Map<String, Value>) {
    for (k, v) in over {
        match (k.as_str(), base.get_mut(&k)) {
            ("ignore", Some(b)) => {
                let mut list = as_list(b.take());
                list.extend(as_list(v));
                *b = Value::Array(list);
            }
            ("overrides", Some(Value::Array(b))) => {
                if let Value::Array(o) = v {
                    b.extend(o);
                } else {
                    base.insert(k, v);
                }
            }
            (_, Some(b)) => merge(b, &v),
            (_, None) => {
                base.insert(k, v);
            }
        }
    }
}

fn as_list(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        Value::Null => vec![],
        other => vec![other],
    }
}

fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                merge(b.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (b, o) => *b = o.clone(),
    }
}

/// The file (and its configuration value) for a preset or pack `name`, looked up from `dir`.
fn find(dir: &Path, name: &str, files: &[&str], key: &str, what: &str) -> Result<(PathBuf, Value), String> {
    let is_path = name.starts_with("./") || name.starts_with("../") || Path::new(name).is_absolute();
    let place = if is_path {
        let p = dir.join(name);
        if !p.exists() {
            return Err(format!("{} does not exist", p.display()));
        }
        p
    } else {
        dir.ancestors()
            .map(|d| d.join("node_modules").join(name))
            .find(|p| p.is_dir())
            .ok_or_else(|| {
                "not found: not a built-in name, a path (`./…`) or a package installed in node_modules"
                    .to_owned()
            })?
    };
    if place.is_file() {
        return Ok((place.clone(), read(&place)?));
    }
    for f in files {
        let p = place.join(f);
        if p.is_file() {
            return Ok((p.clone(), read(&p)?));
        }
    }
    let manifest = place.join("package.json");
    if manifest.is_file() {
        let v = read(&manifest)?;
        if let Some(c) = v.get(key) {
            return Ok((manifest, c.clone()));
        }
        if let Some(main) = v
            .get("main")
            .and_then(Value::as_str)
            .filter(|m| m.ends_with(".json"))
        {
            let p = place.join(main);
            return Ok((p.clone(), read(&p)?));
        }
    }
    Err(format!(
        "{} holds no {what} ({}, or a `{key}` key in package.json)",
        place.display(),
        files.join(", ")
    ))
}

fn read(p: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    jsonc_parser::parse_to_serde_value(&text, &Default::default())
        .map_err(|e| format!("{}: {e}", p.display()))
}

/// A pack as additions: `{ "sections": { "<section>": [hooks] }, "lazyCallbacks": [...], "aliasPatterns": [...] }`.
fn pack_additions(file: &Path, pack: Value) -> Result<Value, String> {
    let at = file.display();
    let Value::Object(obj) = pack else {
        return Err(format!("{at}: a pack must be an object"));
    };
    let mut out = Map::new();
    for (k, v) in obj {
        match k.as_str() {
            "$schema" | "name" | "description" | "version" | "homepage" => {}
            "sections" => {
                let Value::Object(sections) = v else {
                    return Err(format!("{at}: sections must be an object"));
                };
                let mut s = Map::new();
                for (section, hooks) in sections {
                    serde_json::from_value::<Section>(Value::String(section.clone()))
                        .map_err(|_| format!("{at}: sections.{section}: unknown section"))?;
                    let hooks = match hooks {
                        Value::Object(mut o) => o.remove("hooks").unwrap_or(Value::Array(vec![])),
                        other => other,
                    };
                    let list = names(Some(hooks), &format!("{at}: sections.{section}"))?;
                    s.insert(section, Value::from(list));
                }
                out.insert("sections".into(), Value::Object(s));
            }
            "lazyCallbacks" | "aliasPatterns" => {
                let list = names(Some(v), &format!("{at}: {k}"))?;
                out.insert(k, Value::from(list));
            }
            _ => {
                return Err(format!(
                    "{at}: unknown pack key `{k}` (sections, lazyCallbacks, aliasPatterns)"
                ));
            }
        }
    }
    Ok(Value::Object(out))
}

/// Add pack lists to merged settings (`{ "organise": … }`), keeping what is there and each name once.
pub(crate) fn apply(settings: &mut Value, additions: &[Value]) {
    if additions.is_empty() {
        return;
    }
    let Some(root) = settings.as_object_mut() else {
        return;
    };
    let organise = object(root, "organise");
    for a in additions {
        if let Some(Value::Object(sections)) = a.get("sections") {
            let target = object(organise, "sections");
            for (section, hooks) in sections {
                let hooks_of = object(target, section);
                add(hooks_of.entry("hooks").or_insert(Value::Array(vec![])), hooks);
            }
        }
        if let Some(list) = a.get("lazyCallbacks") {
            add(
                organise.entry("lazyCallbacks").or_insert(Value::Array(vec![])),
                list,
            );
        }
        if let Some(list) = a.get("aliasPatterns") {
            let imports = object(organise, "imports");
            let defaults = crate::options::ImportOptions::default().alias_patterns;
            add(
                imports.entry("aliasPatterns").or_insert(Value::from(defaults)),
                list,
            );
        }
    }
}

fn object<'m>(m: &'m mut Map<String, Value>, key: &str) -> &'m mut Map<String, Value> {
    let v = m.entry(key).or_insert_with(|| Value::Object(Map::new()));
    if !v.is_object() {
        *v = Value::Object(Map::new());
    }
    v.as_object_mut().expect("object")
}

fn add(target: &mut Value, list: &Value) {
    let (Value::Array(t), Value::Array(l)) = (target, list) else {
        return;
    };
    for item in l {
        if !t.contains(item) {
            t.push(item.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use crate::config::{Config, Resolved};
    use crate::sections::Section;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("curator-presets-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn settings(c: &Config, file: &Path) -> std::sync::Arc<crate::Settings> {
        match c.resolve(file).unwrap() {
            Resolved::Options(o) => o,
            Resolved::Ignored => panic!("ignored"),
        }
    }

    #[test]
    fn package_preset_with_pack_and_local_hooks() {
        let root = dir("package");
        write(
            &root.join("node_modules/@acme/curator-config/package.json"),
            r#"{ "name": "@acme/curator-config", "curator": {
                "packs": ["./pack.json"],
                "organise": { "onUnsafeMove": "skip" },
                "ignore": ["**/vendor/**"]
            } }"#,
        );
        write(
            &root.join("node_modules/@acme/curator-config/pack.json"),
            r#"{ "name": "acme", "sections": { "state": ["useAcmeState"] }, "lazyCallbacks": ["useAcmeCallback"],
                 "aliasPatterns": ["^@acme/"] }"#,
        );
        write(
            &root.join("node_modules/curator-pack-mobx/curator-pack.json"),
            r#"{ "sections": { "state": { "hooks": ["useLocalObservable"] } } }"#,
        );
        let config = root.join("curator.config.json");
        write(
            &config,
            r#"{
                "preset": ["react-native", "@acme/curator-config"],
                "packs": "curator-pack-mobx",
                "organise": { "sections": { "state": { "hooks": ["useTeamState"] } } },
                "ignore": ["**/legacy/**"]
            }"#,
        );
        let c = Config::load(&config).unwrap().unwrap();
        let s = settings(&c, &root.join("src/A.tsx"));
        // The preset's option applies; the local hook list does not drop the packs' hooks.
        assert_eq!(s.organise.on_unsafe_move, crate::OnUnsafeMove::Skip);
        for h in ["useTeamState", "useAcmeState", "useLocalObservable"] {
            assert_eq!(s.organise.configured_section(h), Some(Section::State), "{h}");
        }
        assert!(s.organise.lazy_callbacks.contains(&"useAcmeCallback".to_owned()));
        // Pack alias patterns are added to the defaults.
        assert!(s.organise.imports.alias_patterns.contains(&"^@/".to_owned()));
        assert!(s.organise.imports.alias_patterns.contains(&"^@acme/".to_owned()));
        // Ignore lists are joined.
        assert!(matches!(
            c.resolve(&root.join("src/vendor/x.ts")).unwrap(),
            Resolved::Ignored
        ));
        assert!(matches!(
            c.resolve(&root.join("src/legacy/x.ts")).unwrap(),
            Resolved::Ignored
        ));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn example_packs_are_valid() {
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        let mut n = 0;
        for entry in fs::read_dir(&packs).unwrap() {
            let file = entry.unwrap().path().join("curator-pack.json");
            let value = super::read(&file).unwrap();
            let a = super::pack_additions(&file, value).unwrap();
            assert!(a.get("sections").is_some(), "{}", file.display());
            n += 1;
        }
        assert!(n >= 4);
    }

    #[test]
    fn path_preset_local_wins_and_errors() {
        let root = dir("path");
        write(
            &root.join("shared/base.json"),
            r#"{ "organise": { "onUnsafeMove": "error" }, "clean": { "level": "aggressive" } }"#,
        );
        let config = root.join("curator.config.json");
        write(
            &config,
            r#"{ "preset": "./shared/base.json", "clean": { "level": "safe" } }"#,
        );
        let c = Config::load(&config).unwrap().unwrap();
        let s = settings(&c, &root.join("A.tsx"));
        assert_eq!(s.organise.on_unsafe_move, crate::OnUnsafeMove::Error);
        assert_eq!(s.clean.level, crate::Level::Safe);

        // A preset naming itself.
        write(&root.join("loop/a.json"), r#"{ "preset": "./b.json" }"#);
        write(&root.join("loop/b.json"), r#"{ "preset": "./a.json" }"#);
        write(&config, r#"{ "preset": "./loop/a.json" }"#);
        let e = Config::load(&config).unwrap_err();
        assert!(e.contains("names itself"), "{e}");

        write(&config, r#"{ "preset": "@nobody/missing" }"#);
        let e = Config::load(&config).unwrap_err();
        assert!(e.contains("not found"), "{e}");

        write(
            &root.join("bad-pack.json"),
            r#"{ "sections": { "nowhere": ["useX"] } }"#,
        );
        write(&config, r#"{ "packs": "./bad-pack.json" }"#);
        let e = Config::load(&config).unwrap_err();
        assert!(e.contains("unknown section"), "{e}");
        fs::remove_dir_all(&root).unwrap();
    }
}
