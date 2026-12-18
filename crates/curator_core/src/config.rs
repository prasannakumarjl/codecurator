//! Configuration files (DESIGN §6.1): discovery, JSON-with-comments parsing, `ignore` globs and
//! per-path `overrides`.
//!
//! Lookup, from a file's folder upwards: `curator.config.json`, `.curatorrc`, `.curatorrc.json`, then a
//! `"curator"` key in `package.json`. The first match wins; there is no cascading between files.
//! Curator reads `organise`, `clean`, `ignore` and `overrides`; other keys (`notes`, `ai`, `scope`, …)
//! are accepted and ignored.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use globset::{Glob, GlobSet, GlobSetBuilder};
use serde_json::Value;

use crate::options::Settings;

pub const CONFIG_FILES: [&str; 3] = ["curator.config.json", ".curatorrc", ".curatorrc.json"];

/// A loaded configuration file.
#[derive(Debug)]
pub struct Config {
    /// File it came from.
    pub path: PathBuf,
    /// Folder that globs are relative to.
    pub root: PathBuf,
    /// `{ "organise": …, "clean": … }`.
    settings: Value,
    ignore: GlobSet,
    overrides: Vec<(GlobSet, Value)>,
    /// Lists added by community packs (`"packs"`), applied after overrides.
    additions: Vec<Value>,
    /// Prepared options per set of matching overrides.
    cache: Mutex<HashMap<Vec<usize>, Arc<Settings>>>,
}

impl Config {
    /// A top-level section of the configuration (`notes`, `ai`, `unused`), overrides not applied.
    pub fn section(&self, key: &str) -> Option<&Value> {
        self.settings.get(key)
    }
}

/// What applies to one file.
#[derive(Debug, Clone)]
pub enum Resolved {
    /// Matched `ignore`, or both `organise.enabled` and `clean.enabled` are false.
    Ignored,
    Options(Arc<Settings>),
}

fn globs(patterns: &[String], context: &str) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(Glob::new(p).map_err(|e| format!("{context}: {e}"))?);
    }
    b.build().map_err(|e| format!("{context}: {e}"))
}

fn string_list(v: Option<&Value>, context: &str) -> Result<Vec<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::String(s)) => Ok(vec![s.clone()]),
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| {
                i.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{context}: expected strings"))
            })
            .collect(),
        Some(_) => Err(format!("{context}: expected a string or a list of strings")),
    }
}

/// Deep merge: objects merge key by key, anything else replaces.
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

impl Config {
    /// Parse a configuration from text. `path` is used for messages and as the glob root.
    pub fn parse(path: &Path, text: &str) -> Result<Config, String> {
        let at = path.display();
        let mut value: Value = jsonc_parser::parse_to_serde_value(text, &Default::default())
            .map_err(|e| format!("{at}: {e}"))?;
        if path.file_name().is_some_and(|n| n == "package.json") {
            value = value.get("curator").cloned().unwrap_or(Value::Null);
        }
        let expanded = match value {
            Value::Object(o) => crate::presets::expand(path, o)?,
            Value::Null => {
                return Config::from_parts(path, Value::Object(Default::default()), vec![], vec![], vec![]);
            }
            _ => return Err(format!("{at}: configuration must be an object")),
        };
        let obj = &expanded.config;
        let settings = settings_of(obj);
        let ignore = string_list(obj.get("ignore"), &format!("{at}: ignore"))?;
        let mut overrides = Vec::new();
        if let Some(list) = obj.get("overrides") {
            let list = list.as_array().ok_or(format!("{at}: overrides must be a list"))?;
            for (i, o) in list.iter().enumerate() {
                let ctx = format!("{at}: overrides[{i}]");
                let files = string_list(o.get("files"), &format!("{ctx}.files"))?;
                let options = match o.get("options") {
                    Some(Value::Object(opts)) => settings_of(opts),
                    None | Some(Value::Null) => Value::Object(Default::default()),
                    Some(_) => return Err(format!("{ctx}.options must be an object")),
                };
                overrides.push((files, options));
            }
        }
        Config::from_parts(path, settings, ignore, overrides, expanded.additions)
    }

    fn from_parts(
        path: &Path,
        settings: Value,
        ignore: Vec<String>,
        overrides: Vec<(Vec<String>, Value)>,
        additions: Vec<Value>,
    ) -> Result<Config, String> {
        let at = path.display();
        let config = Config {
            path: path.to_path_buf(),
            root: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            settings,
            ignore: globs(&ignore, &format!("{at}: ignore"))?,
            overrides: overrides
                .into_iter()
                .enumerate()
                .map(|(i, (files, v))| Ok((globs(&files, &format!("{at}: overrides[{i}].files"))?, v)))
                .collect::<Result<_, String>>()?,
            additions,
            cache: Mutex::new(HashMap::new()),
        };
        // Validate the base options now, so errors show up once and early.
        config.options_for_overrides(vec![])?;
        Ok(config)
    }

    /// Read a configuration file. `Ok(None)` for a `package.json` without a `"curator"` key.
    pub fn load(path: &Path) -> Result<Option<Config>, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if path.file_name().is_some_and(|n| n == "package.json") {
            let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            if v.get("curator").is_none() {
                return Ok(None);
            }
        }
        Config::parse(path, &text).map(Some)
    }

    /// The nearest configuration file at or above `dir`.
    pub fn find(dir: &Path) -> Option<PathBuf> {
        for d in dir.ancestors() {
            for name in CONFIG_FILES {
                let p = d.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
            let pkg = d.join("package.json");
            if pkg.is_file()
                && std::fs::read_to_string(&pkg)
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| v.get("curator").is_some())
            {
                return Some(pkg);
            }
        }
        None
    }

    fn options_for_overrides(&self, matched: Vec<usize>) -> Result<Arc<Settings>, String> {
        if let Some(o) = self.cache.lock().expect("lock").get(&matched) {
            return Ok(o.clone());
        }
        let mut value = self.settings.clone();
        for &i in &matched {
            merge(&mut value, &self.overrides[i].1);
        }
        crate::presets::apply(&mut value, &self.additions);
        let at = self.path.display();
        let mut options = Settings::default();
        if let Some(v) = value.get("organise") {
            options.organise =
                serde_json::from_value(v.clone()).map_err(|e| format!("{at}: organise: {e}"))?;
        }
        if let Some(v) = value.get("notes") {
            options.notes = serde_json::from_value(v.clone()).map_err(|e| format!("{at}: notes: {e}"))?;
        }
        if let Some(v) = value.get("ai") {
            options.ai = serde_json::from_value(v.clone()).map_err(|e| format!("{at}: ai: {e}"))?;
        }
        if let Some(v) = value.get("clean") {
            options.clean = serde_json::from_value(v.clone()).map_err(|e| format!("{at}: clean: {e}"))?;
        }
        if let Some(t) = options
            .clean
            .rules
            .get("hardcodedColors")
            .and_then(|r| r.get("tokens"))
        {
            let rel = t
                .as_str()
                .ok_or_else(|| format!("{at}: clean.rules.hardcodedColors.tokens: expected a path"))?;
            let file = absolute(&self.root.join(rel));
            let text = std::fs::read_to_string(&file).map_err(|e| {
                format!(
                    "{at}: clean.rules.hardcodedColors.tokens: {}: {e}",
                    file.display()
                )
            })?;
            let mut tokens = crate::colors::parse_tokens(&file, &text).map_err(|e| format!("{at}: {e}"))?;
            tokens.import_from = options.clean.rules["hardcodedColors"]
                .get("importFrom")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            options.clean.color_tokens = Some(Arc::new(tokens));
        }
        options.prepare().map_err(|e| format!("{at}: {e}"))?;
        let options = Arc::new(options);
        self.cache.lock().expect("lock").insert(matched, options.clone());
        Ok(options)
    }

    /// Options for one file (`file` absolute, or relative to the current folder).
    pub fn resolve(&self, file: &Path) -> Result<Resolved, String> {
        let rel = relative_to(file, &self.root);
        if self.ignore.is_match(&rel) {
            return Ok(Resolved::Ignored);
        }
        let matched: Vec<usize> = self
            .overrides
            .iter()
            .enumerate()
            .filter(|(_, (g, _))| g.is_match(&rel))
            .map(|(i, _)| i)
            .collect();
        let options = self.options_for_overrides(matched)?;
        Ok(if options.organise.enabled || options.clean.enabled {
            Resolved::Options(options)
        } else {
            Resolved::Ignored
        })
    }
}

/// `{ "organise": …, "clean": … }` from a configuration object (`organize` accepted), nulls dropped.
fn settings_of(obj: &serde_json::Map<String, Value>) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(v) = obj
        .get("organise")
        .or_else(|| obj.get("organize"))
        .filter(|v| !v.is_null())
    {
        out.insert("organise".into(), v.clone());
    }
    if let Some(v) = obj.get("clean").filter(|v| !v.is_null()) {
        out.insert("clean".into(), v.clone());
    }
    for key in ["notes", "ai", "unused", "scope", "base"] {
        if let Some(v) = obj.get(key).filter(|v| !v.is_null()) {
            out.insert(key.into(), v.clone());
        }
    }
    Value::Object(out)
}

fn absolute(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(p))
}

fn relative_to(file: &Path, root: &Path) -> PathBuf {
    let (f, r) = (absolute(file), absolute(root));
    f.strip_prefix(&r).map(Path::to_path_buf).unwrap_or(f)
}

/// Alias patterns from `compilerOptions.paths` of a tsconfig / jsconfig (JSON with comments).
///
/// `"#/*": ["./src/*"]` → `^#/`, `"@store": ["app/store/index"]` → `^@store$`. Entries that point into
/// `node_modules` remap packages (type-check workarounds), so they are not aliases. `extends` is not
/// followed.
/// `compilerOptions.paths` as (specifier prefix, target prefix relative to the tsconfig folder):
/// `"#/*": ["./src/*"]` → `("#/", "src/")`; exact keys give exact pairs (`"crypto"` → `src/platform/crypto.ts`).
/// The first target of each key is used; `node_modules` targets and `*` are skipped. `baseUrl` is applied.
pub fn tsconfig_path_targets(text: &str) -> Vec<(String, String)> {
    let Ok(v) = jsonc_parser::parse_to_serde_value::<Value>(text, &Default::default()) else {
        return vec![];
    };
    let base = v
        .pointer("/compilerOptions/baseUrl")
        .and_then(Value::as_str)
        .unwrap_or(".")
        .trim_start_matches("./")
        .trim_end_matches('/');
    let Some(paths) = v.pointer("/compilerOptions/paths").and_then(Value::as_object) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (key, targets) in paths {
        let Some(first) = targets.as_array().and_then(|t| t.iter().find_map(Value::as_str)) else {
            continue;
        };
        if first.contains("node_modules") || key == "*" {
            continue;
        }
        let target = first.trim_start_matches("./");
        let target = if base.is_empty() || base == "." {
            target.to_owned()
        } else {
            format!("{base}/{target}")
        };
        let pair = match (key.strip_suffix('*'), target.strip_suffix('*')) {
            (Some(k), Some(t)) => (k.to_owned(), t.to_owned()),
            (None, _) => (key.clone(), target.clone()),
            _ => continue,
        };
        out.push(pair);
    }
    out
}

/// `compilerOptions.baseUrl`, relative to the tsconfig folder (`"."` → `""`), when set.
pub fn tsconfig_base_url(text: &str) -> Option<String> {
    let v = jsonc_parser::parse_to_serde_value::<Value>(text, &Default::default()).ok()?;
    let base = v.pointer("/compilerOptions/baseUrl")?.as_str()?;
    Some(
        base.trim_start_matches("./")
            .trim_end_matches('/')
            .trim_start_matches('.')
            .to_owned(),
    )
}

pub fn tsconfig_aliases(text: &str) -> Vec<String> {
    let Ok(v) = jsonc_parser::parse_to_serde_value::<Value>(text, &Default::default()) else {
        return vec![];
    };
    let Some(paths) = v.pointer("/compilerOptions/paths").and_then(Value::as_object) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (key, targets) in paths {
        let targets: Vec<&str> = targets
            .as_array()
            .map(|t| t.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if targets.is_empty() || targets.iter().any(|t| t.contains("node_modules")) {
            continue;
        }
        let pattern = match key.strip_suffix('*') {
            Some(prefix) if !prefix.is_empty() => format!("^{}", regex::escape(prefix)),
            Some(_) => continue, // "*": everything; not an alias
            None => format!("^{}$", regex::escape(key)),
        };
        if !out.contains(&pattern) {
            out.push(pattern);
        }
    }
    out
}

/// Whether a tsconfig makes TypeScript keep unused value imports (`verbatimModuleSyntax`,
/// `preserveValueImports`, `importsNotUsedAsValues: "preserve"`). `extends` is not followed.
pub fn tsconfig_preserves_imports(text: &str) -> bool {
    let Ok(v) = jsonc_parser::parse_to_serde_value::<Value>(text, &Default::default()) else {
        return false;
    };
    let co = |k: &str| v.pointer(&format!("/compilerOptions/{k}")).cloned();
    co("verbatimModuleSyntax") == Some(Value::Bool(true))
        || co("preserveValueImports") == Some(Value::Bool(true))
        || co("importsNotUsedAsValues")
            .and_then(|v| v.as_str().map(str::to_owned))
            .as_deref()
            == Some("preserve")
}

/// What Curator takes from the nearest tsconfig / jsconfig and formatter config.
#[derive(Debug, Default, PartialEq, Eq)]
struct TsInfo {
    aliases: Vec<String>,
    preserves_imports: bool,
    format: crate::format::Format,
}

fn find_tsconfig(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .flat_map(|d| ["tsconfig.json", "jsconfig.json"].map(|n| d.join(n)))
        .find(|p| p.is_file())
}

/// Finds and caches the configuration for many files (one lookup per folder).
pub struct ConfigResolver {
    explicit: Option<Arc<Config>>,
    by_dir: Mutex<HashMap<PathBuf, Option<Arc<Config>>>>,
    loaded: Mutex<HashMap<PathBuf, Arc<Config>>>,
    defaults: Arc<Settings>,
    /// Folder → tsconfig facts that apply there.
    ts_by_dir: Mutex<HashMap<PathBuf, Arc<TsInfo>>>,
    /// (settings, tsconfig facts) → settings extended with them.
    with_ts: Mutex<HashMap<(usize, usize), Arc<Settings>>>,
    /// Sets `clean.allow_new_files` on every result (the CLI, which can create files).
    allow_new_files: bool,
    /// Folder → formatter settings that apply there (each folder looked at once).
    format_by_dir: Mutex<HashMap<PathBuf, crate::format::Format>>,
}

impl ConfigResolver {
    /// `explicit`: a `--config` file that applies to every file instead of discovery.
    pub fn new(explicit: Option<&Path>) -> Result<Self, String> {
        let explicit = match explicit {
            Some(p) => Some(Arc::new(
                Config::load(p)?.ok_or_else(|| format!("{}: no \"curator\" key", p.display()))?,
            )),
            None => None,
        };
        Ok(ConfigResolver {
            explicit,
            by_dir: Mutex::new(HashMap::new()),
            loaded: Mutex::new(HashMap::new()),
            defaults: Arc::new(Settings::default()),
            ts_by_dir: Mutex::new(HashMap::new()),
            with_ts: Mutex::new(HashMap::new()),
            allow_new_files: false,
            format_by_dir: Mutex::new(HashMap::new()),
        })
    }

    /// Let clean rules create files (e.g. move a large file's styles out at `aggressive`).
    pub fn allowing_new_files(mut self) -> Self {
        self.allow_new_files = true;
        self
    }

    /// The configuration that applies to `file`, if any.
    pub fn config_for(&self, file: &Path) -> Result<Option<Arc<Config>>, String> {
        if let Some(c) = &self.explicit {
            return Ok(Some(c.clone()));
        }
        let dir = absolute(file).parent().map(Path::to_path_buf).unwrap_or_default();
        if let Some(c) = self.by_dir.lock().expect("lock").get(&dir) {
            return Ok(c.clone());
        }
        let found = match Config::find(&dir) {
            None => None,
            Some(path) => {
                let cached = self.loaded.lock().expect("lock").get(&path).cloned();
                match cached {
                    Some(c) => Some(c),
                    None => match Config::load(&path)? {
                        Some(c) => {
                            let c = Arc::new(c);
                            self.loaded.lock().expect("lock").insert(path, c.clone());
                            Some(c)
                        }
                        None => None,
                    },
                }
            }
        };
        self.by_dir.lock().expect("lock").insert(dir, found.clone());
        Ok(found)
    }

    /// Settings for `file`: from its configuration, or the defaults, plus tsconfig facts.
    pub fn resolve(&self, file: &Path) -> Result<Resolved, String> {
        let options = match self.config_for(file)? {
            Some(c) => match c.resolve(file)? {
                Resolved::Ignored => return Ok(Resolved::Ignored),
                Resolved::Options(o) => o,
            },
            None => self.defaults.clone(),
        };
        let ts = self.ts_for(file);
        let want_aliases = options.organise.imports.enabled && options.organise.imports.detect_aliases;
        if (!want_aliases || ts.aliases.is_empty())
            && !ts.preserves_imports
            && !self.allow_new_files
            && !ts.format.formatter
        {
            return Ok(Resolved::Options(options));
        }
        let key = (Arc::as_ptr(&options) as usize, Arc::as_ptr(&ts) as usize);
        if let Some(o) = self.with_ts.lock().expect("lock").get(&key) {
            return Ok(Resolved::Options(o.clone()));
        }
        let mut extended = (*options).clone();
        if want_aliases {
            extended.organise.imports.add_alias_patterns(&ts.aliases);
        }
        extended.clean.ts_preserves_imports = ts.preserves_imports;
        extended.clean.allow_new_files = self.allow_new_files;
        extended.organise.imports.format = ts.format.clone();
        extended.clean.format = ts.format.clone();
        extended.prepare()?;
        let extended = Arc::new(extended);
        self.with_ts.lock().expect("lock").insert(key, extended.clone());
        Ok(Resolved::Options(extended))
    }

    /// The formatter settings for `dir`: its own config, else its parent's (cached per folder).
    fn format_for(&self, dir: &Path) -> crate::format::Format {
        if let Some(f) = self.format_by_dir.lock().expect("lock").get(dir) {
            return f.clone();
        }
        let f = crate::format::Format::in_dir(dir)
            .or_else(|| dir.parent().map(|p| self.format_for(p)))
            .unwrap_or_default();
        self.format_by_dir
            .lock()
            .expect("lock")
            .insert(dir.to_path_buf(), f.clone());
        f
    }

    fn ts_for(&self, file: &Path) -> Arc<TsInfo> {
        let dir = absolute(file).parent().map(Path::to_path_buf).unwrap_or_default();
        if let Some(a) = self.ts_by_dir.lock().expect("lock").get(&dir) {
            return a.clone();
        }
        let mut info = find_tsconfig(&dir)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| TsInfo {
                aliases: tsconfig_aliases(&t),
                preserves_imports: tsconfig_preserves_imports(&t),
                format: Default::default(),
            })
            .unwrap_or_default();
        info.format = self.format_for(&dir);
        let info = Arc::new(info);
        // Share one Arc per distinct result, so settings are extended once per tsconfig.
        let mut map = self.ts_by_dir.lock().expect("lock");
        let shared = map.values().find(|a| **a == info).cloned().unwrap_or(info);
        map.insert(dir, shared.clone());
        shared
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OnUnsafeMove;
    use crate::options::{Level, Options};
    use crate::sections::Section;

    fn options(r: Resolved) -> Arc<Settings> {
        match r {
            Resolved::Options(o) => o,
            Resolved::Ignored => panic!("ignored"),
        }
    }

    #[test]
    fn jsonc_with_overrides_and_ignore() {
        let c = Config::parse(
            Path::new("/repo/curator.config.json"),
            r#"{
                // comments and trailing commas are fine
                "$schema": "https://codecurator.io/schema.json",
                "preset": "react-native",
                "scope": "changed",
                "organise": {
                    "onUnsafeMove": "hoist",
                    "sections": { "handlers": { "hooks": ["usePreventDoubleTap"] } },
                },
                "clean": { "level": "safe" },
                "ignore": ["**/legacy/**", "**/*.generated.*"],
                "overrides": [
                    { "files": "src/app/**", "options": { "organise": { "onUnsafeMove": "error" } } },
                    { "files": "src/app/**", "options": { "clean": { "rules": { "unusedImports": "report" } } } },
                ],
            }"#,
        )
        .unwrap();
        let base = options(c.resolve(Path::new("/repo/src/components/A.tsx")).unwrap());
        assert_eq!(base.organise.on_unsafe_move, OnUnsafeMove::Hoist);
        assert_eq!(
            base.organise.configured_section("usePreventDoubleTap"),
            Some(Section::Handlers)
        );
        let app = options(c.resolve(Path::new("/repo/src/app/page.tsx")).unwrap());
        assert_eq!(app.organise.on_unsafe_move, OnUnsafeMove::Error);
        assert_eq!(base.clean.rule_level("unusedImports").unwrap(), Level::Safe);
        assert_eq!(app.clean.rule_level("unusedImports").unwrap(), Level::Report);
        // Overrides merge into the base: the hook list is kept.
        assert_eq!(
            app.organise.configured_section("usePreventDoubleTap"),
            Some(Section::Handlers)
        );
        assert!(matches!(
            c.resolve(Path::new("/repo/src/legacy/Old.tsx")).unwrap(),
            Resolved::Ignored
        ));
        assert!(matches!(
            c.resolve(Path::new("/repo/src/api.generated.ts")).unwrap(),
            Resolved::Ignored
        ));
    }

    #[test]
    fn aliases_from_tsconfig_paths() {
        let a = tsconfig_aliases(
            r##"{
                "extends": "@react-native/typescript-config",
                "compilerOptions": { "paths": {
                    "#/*": ["./src/*"],
                    "@store": ["app/store/index"],
                    "crypto": ["./src/platform/crypto.ts"],
                    // type-check workaround, not an alias
                    "expo-file-system/build/*": ["./node_modules/expo-file-system/build/*"],
                    "*": ["./types/*"],
                } }
            }"##,
        );
        assert_eq!(a, vec!["^\\#/".to_string(), "^@store$".into(), "^crypto$".into()]);
        let mut o = Options::default();
        o.imports.add_alias_patterns(&a);
        o.prepare().unwrap();
        assert!(o.imports.is_alias("#/lib/strings"));
        assert!(!o.imports.is_alias("@store/x"));
        assert!(o.imports.is_alias("@store"));
    }

    #[test]
    fn package_json_key_and_errors() {
        let c = Config::parse(
            Path::new("/repo/package.json"),
            r#"{ "name": "app", "curator": { "organise": { "unknownHooks": "derived" } } }"#,
        )
        .unwrap();
        assert_eq!(
            options(c.resolve(Path::new("/repo/A.tsx")).unwrap())
                .organise
                .unknown_hooks,
            Section::Derived
        );

        let e = Config::parse(
            Path::new("/r/curator.config.json"),
            r#"{ "organise": { "ordr": [] } }"#,
        )
        .unwrap_err();
        assert!(e.contains("ordr"), "{e}");
        let e = Config::parse(Path::new("/r/curator.config.json"), r#"{ "ignore": ["[" ] }"#).unwrap_err();
        assert!(e.contains("ignore"), "{e}");
        let disabled = Config::parse(
            Path::new("/r/curator.config.json"),
            r#"{ "organise": { "enabled": false }, "clean": { "enabled": false } }"#,
        )
        .unwrap();
        assert!(matches!(
            disabled.resolve(Path::new("/r/A.tsx")).unwrap(),
            Resolved::Ignored
        ));
        let e = Config::parse(
            Path::new("/r/curator.config.json"),
            r#"{ "clean": { "levle": "safe" } }"#,
        )
        .unwrap_err();
        assert!(e.contains("levle"), "{e}");
    }

    #[test]
    fn tsconfig_import_preservation() {
        assert!(tsconfig_preserves_imports(
            r#"{ "compilerOptions": { "verbatimModuleSyntax": true } }"#
        ));
        assert!(tsconfig_preserves_imports(
            r#"{ "compilerOptions": { "importsNotUsedAsValues": "preserve" } }"#
        ));
        assert!(!tsconfig_preserves_imports(
            r#"{ "compilerOptions": { "strict": true } }"#
        ));
    }
}
