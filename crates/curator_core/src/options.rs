//! Organiser options: the `organise` block of `curator.config.json` (DESIGN §6.1).
//!
//! Deserialize, then call [`Options::prepare`] once to compile patterns before use.

use std::collections::BTreeMap;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::sections::Section;

/// What to do when a dependency forces a statement above its section (DESIGN §7.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnUnsafeMove {
    /// Use the dependency-correct order closest to the standard (reported as info).
    #[default]
    Hoist,
    /// Leave the component unchanged and report a warning.
    Skip,
    /// Leave the component unchanged and report an error.
    Error,
}

/// Team-specific hooks for one section.
///
/// A hook listed here is *known*: it goes to this section, and (unless the section is `effects`) it is
/// treated as not registering effects, so it no longer keeps its order relative to other custom hooks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct SectionHooks {
    pub hooks: Vec<String>,
    /// Regular expression on the hook name, e.g. `^use\w+Store$`.
    #[serde(rename = "match")]
    pub pattern: Option<String>,
}

/// Import groups, in output order (DESIGN §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportGroup {
    /// `react`, `react-native`, `react-dom` and their subpaths.
    React,
    /// Packages from `node_modules`.
    External,
    /// Project aliases (`aliasPatterns`).
    Alias,
    /// `./` and `../`.
    Relative,
    /// Style modules (`*.styles`, `styles`, `*.css`, …), relative or aliased.
    Styles,
    /// Images, fonts, JSON, … (by extension).
    Assets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ImportOptions {
    pub enabled: bool,
    pub groups: Vec<ImportGroup>,
    /// Regular expressions for project-alias specifiers.
    pub alias_patterns: Vec<String>,
    /// Merge several imports of one module into one statement.
    pub merge_duplicates: bool,
    /// Also treat `compilerOptions.paths` of the nearest `tsconfig.json` / `jsconfig.json` as aliases.
    pub detect_aliases: bool,
    /// The project's formatter settings, for imports Curator rewrites. Detected, not configured.
    #[serde(skip)]
    pub format: crate::format::Format,
    #[serde(skip)]
    alias_regexes: Vec<Regex>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        let mut o = ImportOptions {
            enabled: true,
            groups: vec![
                ImportGroup::React,
                ImportGroup::External,
                ImportGroup::Alias,
                ImportGroup::Relative,
                ImportGroup::Styles,
                ImportGroup::Assets,
            ],
            alias_patterns: ["^@/", "^~/", "^packages/", "^apps/"].map(String::from).to_vec(),
            merge_duplicates: true,
            detect_aliases: true,
            format: crate::format::Format::default(),
            alias_regexes: vec![],
        };
        o.alias_regexes = o
            .alias_patterns
            .iter()
            .map(|p| Regex::new(p).expect("valid default"))
            .collect();
        o
    }
}

impl ImportOptions {
    /// Add alias patterns (already regular expressions) not yet present. Call `Options::prepare` after.
    pub fn add_alias_patterns(&mut self, patterns: &[String]) {
        for p in patterns {
            if !self.alias_patterns.contains(p) {
                self.alias_patterns.push(p.clone());
            }
        }
    }

    pub fn is_alias(&self, specifier: &str) -> bool {
        self.alias_regexes.iter().any(|r| r.is_match(specifier))
    }

    /// Output rank of a group; groups left out of `groups` go last, in default order.
    pub fn rank(&self, group: ImportGroup) -> usize {
        self.groups
            .iter()
            .position(|g| *g == group)
            .unwrap_or(self.groups.len() + group as usize)
    }
}

/// Where something goes relative to the components of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    Before,
    #[default]
    After,
}

/// Top-level layout of a file (DESIGN §5.1 "Around the component" and "Other file kinds").
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ModuleOptions {
    pub enabled: bool,
    /// `StyleSheet.create`, styled-components, `css`, `cva`: below the components (default) or above.
    pub styles: Placement,
    /// Private helper functions: above the components (default) or below.
    pub helpers: Placement,
    /// Order `beforeEach` / `afterEach` / tests inside `describe` blocks too.
    pub test_blocks: bool,
    /// Force a file kind instead of detecting it (use in `overrides`, or `fileKinds`).
    pub kind: Option<crate::module::FileKind>,
}

impl Default for ModuleOptions {
    fn default() -> Self {
        ModuleOptions {
            enabled: true,
            styles: Placement::After,
            helpers: Placement::Before,
            test_blocks: true,
            kind: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Options {
    pub enabled: bool,
    /// Section order. Sections left out keep their default relative order, after the listed ones.
    pub order: Vec<Section>,
    /// Team-specific hooks per section; checked before the built-in tables.
    pub sections: BTreeMap<Section, SectionHooks>,
    /// Section for custom hooks Curator does not know.
    pub unknown_hooks: Section,
    /// Extra hooks whose function arguments run later, like `useCallback` (e.g. `useNonReactiveCallback`).
    pub lazy_callbacks: Vec<String>,
    pub on_unsafe_move: OnUnsafeMove,
    pub imports: ImportOptions,
    pub module: ModuleOptions,
    /// Accepted for forward compatibility; not implemented yet.
    pub sort_within_section: bool,
    /// Accepted for forward compatibility; not implemented yet.
    pub section_markers: bool,
    #[serde(skip)]
    compiled: Vec<(Section, Regex)>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            enabled: true,
            order: Section::DEFAULT_ORDER.to_vec(),
            sections: BTreeMap::new(),
            unknown_hooks: Section::Routing,
            lazy_callbacks: vec![],
            on_unsafe_move: OnUnsafeMove::Hoist,
            imports: ImportOptions::default(),
            module: ModuleOptions::default(),
            sort_within_section: false,
            section_markers: false,
            compiled: vec![],
        }
    }
}

impl Options {
    /// Compile patterns. Call once after deserializing; errors name the bad pattern.
    pub fn prepare(&mut self) -> Result<(), String> {
        self.compiled.clear();
        for (section, hooks) in &self.sections {
            if let Some(p) = &hooks.pattern {
                let re =
                    Regex::new(p).map_err(|e| format!("organise.sections.{}.match: {e}", section.name()))?;
                self.compiled.push((*section, re));
            }
        }
        self.imports.alias_regexes = self
            .imports
            .alias_patterns
            .iter()
            .map(|p| Regex::new(p).map_err(|e| format!("organise.imports.aliasPatterns: {e}")))
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    /// Section configured for a hook name, if the team listed or matched it.
    pub fn configured_section(&self, hook: &str) -> Option<Section> {
        self.sections
            .iter()
            .find(|(_, h)| h.hooks.iter().any(|n| n == hook))
            .map(|(s, _)| *s)
            .or_else(|| {
                self.compiled
                    .iter()
                    .find(|(_, re)| re.is_match(hook))
                    .map(|(s, _)| *s)
            })
    }

    /// Sort rank of a section: `Props` is always 0.
    pub fn rank(&self, section: Section) -> usize {
        if section == Section::Props {
            return 0;
        }
        if let Some(i) = self.order.iter().position(|s| *s == section) {
            return i + 1;
        }
        let missing = Section::DEFAULT_ORDER.iter().filter(|s| !self.order.contains(s));
        self.order.len() + 1 + missing.take_while(|s| **s != section).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_follow_order() {
        let o = Options::default();
        assert_eq!(o.rank(Section::Props), 0);
        assert_eq!(o.rank(Section::Routing), 1);
        assert_eq!(o.rank(Section::Render), 8);
        let custom = Options {
            order: vec![Section::State, Section::Routing],
            ..Options::default()
        };
        assert_eq!(custom.rank(Section::State), 1);
        assert_eq!(custom.rank(Section::Routing), 2);
        assert_eq!(custom.rank(Section::Store), 3);
        assert_eq!(custom.rank(Section::Render), 8);
    }

    #[test]
    fn parses_design_example() {
        let mut o: Options = serde_json::from_str(
            r#"{
                "enabled": true,
                "order": ["routing", "store", "data", "state", "derived", "effects", "handlers", "render"],
                "sections": {
                    "store": { "hooks": ["useSelector", "useDispatch", "useAppSelector"], "match": "^use\\w+Store$" },
                    "handlers": { "hooks": ["usePreventDoubleTap"] }
                },
                "unknownHooks": "routing",
                "sortWithinSection": false,
                "imports": { "groups": ["react", "external", "alias", "relative", "styles", "assets"],
                             "aliasPatterns": ["^@/", "^packages/", "^apps/"] },
                "onUnsafeMove": "skip",
                "sectionMarkers": false
            }"#,
        )
        .unwrap();
        o.prepare().unwrap();
        assert_eq!(o.on_unsafe_move, OnUnsafeMove::Skip);
        assert_eq!(o.configured_section("useCartStore"), Some(Section::Store));
        assert_eq!(
            o.configured_section("usePreventDoubleTap"),
            Some(Section::Handlers)
        );
        assert_eq!(o.configured_section("useOther"), None);
        assert!(o.imports.is_alias("@/components/Button"));
    }

    #[test]
    fn bad_pattern_is_reported() {
        let mut o: Options =
            serde_json::from_str(r#"{ "sections": { "store": { "match": "(" } } }"#).unwrap();
        assert!(o.prepare().unwrap_err().contains("organise.sections.store.match"));
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(serde_json::from_str::<Options>(r#"{ "onUnsafeMov": "skip" }"#).is_err());
    }
}

// ---------------------------------------------------------------------------------------------
// Clean (DESIGN §5.2)

/// How far a clean rule goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Rule disabled.
    Off,
    /// Report only; never change code.
    Report,
    /// Fix what is proven safe; report the rest.
    #[default]
    Safe,
    /// Also fix what `safe` only reports, where possible.
    Aggressive,
}

/// When to keep an unused `React` import from `react`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeepReact {
    /// Keep it in files that contain JSX (classic JSX runtime needs `React` in scope).
    #[default]
    Jsx,
    Always,
    /// Treat it like any other import (automatic JSX runtime).
    Never,
}

/// The `clean` block. Rule entries are a level (`"safe"`) or an object (`{ "level": "safe", … }`).
/// Rules Curator does not implement yet are accepted and ignored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct CleanOptions {
    pub enabled: bool,
    pub level: Level,
    pub rules: BTreeMap<String, serde_json::Value>,
    /// Set from `tsconfig.json` (`verbatimModuleSyntax` / `preserveValueImports` /
    /// `importsNotUsedAsValues: "preserve"`): TypeScript keeps unused value imports, so removing a
    /// whole import would stop loading the module.
    #[serde(skip)]
    pub ts_preserves_imports: bool,
    /// Theme colours from `clean.rules.hardcodedColors.tokens`, loaded by the config.
    #[serde(skip)]
    pub color_tokens: Option<std::sync::Arc<crate::colors::ColorTokens>>,
    /// The caller can create files (the CLI): lets `aggressive` move a large file's styles out.
    #[serde(skip)]
    pub allow_new_files: bool,
    /// The project's formatter settings, for imports clean rewrites. Detected, not configured.
    #[serde(skip)]
    pub format: crate::format::Format,
}

impl Default for CleanOptions {
    fn default() -> Self {
        CleanOptions {
            enabled: true,
            level: Level::Safe,
            rules: BTreeMap::new(),
            ts_preserves_imports: false,
            color_tokens: None,
            allow_new_files: false,
            format: crate::format::Format::default(),
        }
    }
}

impl CleanOptions {
    pub fn defaults() -> Self {
        CleanOptions::default()
    }

    /// Default level of a rule (DESIGN §5.2).
    pub fn rule_default(rule: &str) -> Level {
        match rule {
            "console" => Level::Off,
            "unusedHookResults" | "unusedProps" | "lintSuppressions" | "maxFileLines" | "magicTimers"
            | "emptyHandlers" | "hardcodedStrings" => Level::Report,
            _ => Level::Safe,
        }
    }

    /// Whether the user chose this rule's level (its own setting, or a block level other than `safe`).
    pub fn is_explicit(&self, rule: &str) -> bool {
        self.rules.contains_key(rule) || self.level != Level::Safe
    }

    /// Effective level of a rule: its own setting, else derived from its default and the block level
    /// (`off` turns everything off; `report` makes fixing rules report; opt-in rules stay off).
    pub fn rule_level(&self, rule: &str) -> Result<Level, String> {
        let parse = |v: &serde_json::Value| {
            serde_json::from_value(v.clone()).map_err(|e| format!("clean.rules.{rule}: {e}"))
        };
        let derived = match (Self::rule_default(rule), self.level) {
            (_, Level::Off) | (Level::Off, _) => Level::Off,
            (Level::Report, _) => Level::Report,
            (_, block) => block,
        };
        match self.rules.get(rule) {
            None => Ok(derived),
            Some(v @ serde_json::Value::String(_)) => parse(v),
            Some(serde_json::Value::Object(o)) => o.get("level").map_or(Ok(derived), parse),
            Some(_) => Err(format!("clean.rules.{rule}: expected a level or an object")),
        }
    }

    /// `keepReact` of the `unusedImports` rule.
    pub fn keep_react(&self) -> Result<KeepReact, String> {
        match self.rules.get("unusedImports").and_then(|r| r.get("keepReact")) {
            None => Ok(KeepReact::Jsx),
            Some(v) => serde_json::from_value(v.clone())
                .map_err(|e| format!("clean.rules.unusedImports.keepReact: {e}")),
        }
    }

    /// Check rule values early, so errors show once.
    pub fn validate(&self) -> Result<(), String> {
        for rule in self.rules.keys() {
            self.rule_level(rule)?;
        }
        self.keep_react()?;
        Ok(())
    }

    /// A numeric option of a rule (`{ "maxFileLines": { "max": 400 } }`).
    pub fn rule_number(&self, rule: &str, key: &str) -> Option<u64> {
        self.rules.get(rule)?.get(key)?.as_u64()
    }

    /// A list option of a rule (`{ "console": { "methods": ["log"] } }`).
    pub fn rule_strings(&self, rule: &str, key: &str) -> Option<Vec<String>> {
        let list = self.rules.get(rule)?.get(key)?.as_array()?;
        Some(
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        )
    }
}

/// The `notes` block (DESIGN §5.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NotesOptions {
    pub enabled: bool,
    /// Folder for sidecars, relative to the project root (git top level, else the current folder).
    pub root: String,
    /// Regular expression for ticket ids.
    pub ticket_pattern: String,
    /// Warnings stay in the code (always true in v0.1; accepted for forward compatibility).
    pub keep_warnings_inline: bool,
    /// TODOs older than this are reported as stale by `notes list`.
    pub todo_stale_days: u32,
}

impl Default for NotesOptions {
    fn default() -> Self {
        NotesOptions {
            enabled: true,
            root: ".curator".into(),
            ticket_pattern: r"[A-Z][A-Z0-9]+-\d+".into(),
            keep_warnings_inline: true,
            todo_stale_days: 90,
        }
    }
}

/// Agent files `curator rules export` writes.
pub const RULE_TARGETS: [&str; 5] = ["agents", "claude", "cursor", "copilot", "windsurf"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct AiOptions {
    /// Targets for `curator rules export` (`agents`, `claude`, `cursor`, `copilot`, `windsurf`).
    /// Empty: `agents` plus every target whose file already exists.
    pub rules: Vec<String>,
    /// `curator map` also writes folder summaries to `.curator/summaries/`.
    pub folder_summaries: bool,
    /// Accepted for configs written from DESIGN §6.1; the map is always available.
    pub map: Option<bool>,
}

/// Everything that applies to one file: the `organise` and `clean` blocks.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(alias = "organize")]
    pub organise: Options,
    pub clean: CleanOptions,
    pub notes: NotesOptions,
    pub ai: AiOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            organise: Options::default(),
            clean: CleanOptions::defaults(),
            notes: NotesOptions::default(),
            ai: AiOptions::default(),
        }
    }
}

impl Settings {
    pub fn prepare(&mut self) -> Result<(), String> {
        self.organise.prepare()?;
        regex::Regex::new(&self.notes.ticket_pattern).map_err(|e| format!("notes.ticketPattern: {e}"))?;
        if let Some(bad) = self.ai.rules.iter().find(|t| !RULE_TARGETS.contains(&t.as_str())) {
            return Err(format!(
                "ai.rules: unknown target `{bad}` (use {})",
                RULE_TARGETS.join(", ")
            ));
        }
        self.clean.validate()
    }
}

#[cfg(test)]
mod clean_tests {
    use super::*;

    #[test]
    fn rule_levels() {
        let c: CleanOptions = serde_json::from_str(
            r#"{ "level": "safe", "rules": { "unusedImports": { "level": "aggressive", "keepReact": "never" },
                 "console": "off", "hardcodedColors": { "level": "safe", "tokens": "src/theme/colors.ts" } } }"#,
        )
        .unwrap();
        assert_eq!(c.rule_level("unusedImports").unwrap(), Level::Aggressive);
        assert_eq!(c.rule_level("console").unwrap(), Level::Off);
        assert_eq!(c.rule_level("somethingElse").unwrap(), Level::Safe);
        assert_eq!(c.keep_react().unwrap(), KeepReact::Never);
        let bad: CleanOptions =
            serde_json::from_str(r#"{ "rules": { "unusedImports": "sometimes" } }"#).unwrap();
        assert!(bad.validate().is_err());
    }
}
