//! The project's formatter settings, so that imports Curator rewrites (merged, or with names
//! removed) come out the way Prettier or Biome would print them, and a formatter check run right
//! after `curator` passes.
//!
//! Read from the nearest Biome config (`biome.json`, `biome.jsonc`) or Prettier config
//! (`.prettierrc*`, `prettier.config.*`, `"prettier"` in `package.json`); Prettier also falls back
//! to `.editorconfig` (`max_line_length`, `indent_style`, `indent_size`), as Prettier does.
//! Without a formatter, Curator keeps the file's own style (a wrapped import stays wrapped).

use std::path::Path;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Format {
    /// A formatter config was found: lay imports out exactly by width.
    pub formatter: bool,
    /// Longest line; a longer import is wrapped one name per line.
    pub width: usize,
    /// One level of indentation for wrapped names.
    pub indent: String,
    /// `,` after the last name of a wrapped import.
    pub trailing_comma: bool,
    /// `{ a }` rather than `{a}`.
    pub bracket_spacing: bool,
}

impl Default for Format {
    /// No formatter: Curator's own style.
    fn default() -> Self {
        Format {
            formatter: false,
            width: 100,
            indent: "  ".into(),
            trailing_comma: true,
            bracket_spacing: true,
        }
    }
}

const PRETTIER_FILES: &[&str] = &[
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.json5",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".prettierrc.toml",
    ".prettierrc.js",
    ".prettierrc.cjs",
    ".prettierrc.mjs",
    ".prettierrc.ts",
    "prettier.config.js",
    "prettier.config.cjs",
    "prettier.config.mjs",
    "prettier.config.ts",
];

impl Format {
    /// Settings for files in `dir`: the nearest formatter config, searching up to the file system root.
    pub fn detect(dir: &Path) -> Format {
        dir.ancestors().find_map(Format::in_dir).unwrap_or_default()
    }

    /// The formatter config in `dir` itself, if there is one (not its parents).
    pub fn in_dir(d: &Path) -> Option<Format> {
        for name in ["biome.json", "biome.jsonc"] {
            if let Ok(text) = std::fs::read_to_string(d.join(name))
                && let Some(f) = Format::biome(&text)
            {
                return Some(f);
            }
        }
        // One directory listing instead of a read per possible Prettier file name.
        let names: Vec<String> = std::fs::read_dir(d)
            .ok()?
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        if let Some(name) = PRETTIER_FILES.iter().find(|n| names.iter().any(|x| x == *n))
            && let Ok(text) = std::fs::read_to_string(d.join(name))
        {
            return Some(Format::prettier(&prettier_values(&text), editorconfig(d)));
        }
        if names.iter().any(|n| n == "package.json")
            && let Ok(text) = std::fs::read_to_string(d.join("package.json"))
            && let Some(p) = parse_json(&text).and_then(|v| v.get("prettier").cloned())
        {
            // A string names a shared config package: its values are unknown, use defaults.
            let values = if p.is_object() { p } else { Value::Null };
            return Some(Format::prettier(&values, editorconfig(d)));
        }
        None
    }

    /// From a Biome config; `None` when its formatter is turned off.
    pub fn biome(text: &str) -> Option<Format> {
        let v = parse_json(text)?;
        let get = |key: &str| {
            v.pointer(&format!("/javascript/formatter/{key}"))
                .filter(|x| !x.is_null())
                .or_else(|| v.pointer(&format!("/formatter/{key}")))
                .cloned()
        };
        if get("enabled") == Some(Value::Bool(false)) {
            return None;
        }
        let width = get("lineWidth").and_then(|w| w.as_u64()).unwrap_or(80) as usize;
        let size = get("indentWidth")
            .or_else(|| get("indentSize"))
            .and_then(|w| w.as_u64())
            .unwrap_or(2) as usize;
        let tabs = get("indentStyle")
            .and_then(|s| s.as_str().map(str::to_owned))
            .as_deref()
            != Some("space");
        let commas = get("trailingCommas")
            .or_else(|| get("trailingComma"))
            .and_then(|s| s.as_str().map(str::to_owned));
        Some(Format {
            formatter: true,
            width,
            indent: if tabs { "\t".into() } else { " ".repeat(size) },
            trailing_comma: commas.as_deref() != Some("none"),
            bracket_spacing: get("bracketSpacing").and_then(|b| b.as_bool()).unwrap_or(true),
        })
    }

    /// From Prettier options (a JSON object, or `Null` for defaults) and `.editorconfig` values.
    pub fn prettier(v: &Value, editor: EditorConfig) -> Format {
        let num = |k: &str| v.get(k).and_then(Value::as_u64).map(|n| n as usize);
        let width = num("printWidth").or(editor.max_line_length).unwrap_or(80);
        let size = num("tabWidth").or(editor.indent_size).unwrap_or(2);
        let tabs = v
            .get("useTabs")
            .and_then(Value::as_bool)
            .or(editor.tabs)
            .unwrap_or(false);
        let commas = v.get("trailingComma").and_then(Value::as_str);
        Format {
            formatter: true,
            width,
            indent: if tabs { "\t".into() } else { " ".repeat(size) },
            trailing_comma: commas != Some("none"),
            bracket_spacing: v.get("bracketSpacing").and_then(Value::as_bool).unwrap_or(true),
        }
    }

    /// `head{ names }tail` on one line when it fits, else one name per line.
    /// `head` is e.g. `import Default, ` or `import type `; `tail` is ` from './x';`.
    pub fn named_import(&self, head: &str, names: &[&str], tail: &str) -> String {
        let pad = if self.bracket_spacing { " " } else { "" };
        let one = format!("{head}{{{pad}{}{pad}}}{tail}", names.join(", "));
        if one.chars().count() <= self.width {
            return one;
        }
        let mut s = format!("{head}{{\n");
        for (k, n) in names.iter().enumerate() {
            s.push_str(&self.indent);
            s.push_str(n);
            if k + 1 < names.len() || self.trailing_comma {
                s.push(',');
            }
            s.push('\n');
        }
        s.push('}');
        s.push_str(tail);
        s
    }
}

impl Format {
    /// With a formatter, whether replacing `span` by `replacement` (one line) would make its line
    /// longer than the line width when it was not before. The formatter would then re-wrap the
    /// line, so a `check` right after `curator` would fail.
    pub fn overflows(&self, source: &str, span: (u32, u32), replacement: &str) -> bool {
        if !self.formatter || replacement.contains('\n') {
            return false;
        }
        let (start, end) = (span.0 as usize, span.1 as usize);
        let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = source[end..].find('\n').map_or(source.len(), |i| end + i);
        // A span over several lines becomes one line: start of its first line + replacement + rest
        // of its last line. Before, the longest of those lines.
        let old_longest = |s: &str| s.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        let width = |s: &str| {
            s.chars()
                .map(|c| if c == '\t' { self.indent_width() } else { 1 })
                .sum::<usize>()
        };
        let old = if source[start..end].contains('\n') {
            old_longest(&source[line_start..line_end])
        } else {
            width(&source[line_start..line_end])
        };
        let new = width(&source[line_start..start]) + width(replacement) + width(&source[end..line_end]);
        new > self.width && new > old
    }

    /// Columns one indentation level takes (a tab counts as the indent width the formatter uses).
    fn indent_width(&self) -> usize {
        if self.indent == "\t" { 2 } else { self.indent.len() }
    }
}

fn parse_json(text: &str) -> Option<Value> {
    jsonc_parser::parse_to_serde_value::<Value>(text, &Default::default()).ok()
}

/// Prettier options from a config file: JSON, or `key: value` / `key = value` lines (YAML, TOML),
/// or the literal options of a JavaScript config. Unknown forms give the defaults.
fn prettier_values(text: &str) -> Value {
    if let Some(v) = parse_json(text).filter(Value::is_object) {
        return v;
    }
    let mut map = serde_json::Map::new();
    for key in [
        "printWidth",
        "tabWidth",
        "useTabs",
        "trailingComma",
        "bracketSpacing",
    ] {
        let Some(i) = text.find(key) else { continue };
        let rest = text[i + key.len()..].trim_start();
        let Some(rest) = rest.strip_prefix([':', '=']) else {
            continue;
        };
        let raw: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '"' || *c == '\'')
            .collect();
        let raw = raw.trim_matches(['"', '\'']);
        let value = if let Ok(n) = raw.parse::<u64>() {
            Value::from(n)
        } else if let Ok(b) = raw.parse::<bool>() {
            Value::from(b)
        } else {
            Value::from(raw)
        };
        map.insert(key.into(), value);
    }
    Value::Object(map)
}

/// The `.editorconfig` values Prettier reads, from the `[*]` (or first JS-matching) section.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EditorConfig {
    pub max_line_length: Option<usize>,
    pub indent_size: Option<usize>,
    pub tabs: Option<bool>,
}

fn editorconfig(dir: &Path) -> EditorConfig {
    dir.ancestors()
        .find_map(|d| std::fs::read_to_string(d.join(".editorconfig")).ok())
        .map(|t| parse_editorconfig(&t))
        .unwrap_or_default()
}

pub fn parse_editorconfig(text: &str) -> EditorConfig {
    let mut out = EditorConfig::default();
    let mut applies = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            let glob = line.trim_matches(['[', ']']);
            applies = glob == "*" || ["js", "ts", "jsx", "tsx"].iter().any(|e| glob.contains(e));
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if !applies {
            continue;
        }
        let (k, v) = (k.trim(), v.trim());
        match k {
            "max_line_length" => out.max_line_length = v.parse().ok(),
            "indent_size" => out.indent_size = v.parse().ok(),
            "indent_style" => out.tabs = Some(v == "tab"),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_values() {
        let f = Format::biome(r#"{ "formatter": { "lineWidth": 80 } }"#).unwrap();
        assert_eq!((f.width, f.indent.as_str(), f.trailing_comma), (80, "\t", true));
        let f = Format::biome(
            r#"{ "formatter": { "indentStyle": "space", "indentWidth": 4, "lineWidth": 140 },
                 "javascript": { "formatter": { "trailingCommas": "none", "bracketSpacing": false } } }"#,
        )
        .unwrap();
        assert_eq!(f.width, 140);
        assert_eq!(f.indent, "    ");
        assert!(!f.trailing_comma && !f.bracket_spacing);
        assert!(Format::biome(r#"{ "formatter": { "enabled": false } }"#).is_none());
    }

    #[test]
    fn prettier_values_from_each_form() {
        let none = EditorConfig::default();
        let json = Format::prettier(
            &prettier_values(r#"{ "printWidth": 120, "useTabs": true }"#),
            none,
        );
        assert_eq!((json.width, json.indent.as_str()), (120, "\t"));
        let yaml = Format::prettier(&prettier_values("printWidth: 100\ntrailingComma: none\n"), none);
        assert_eq!(yaml.width, 100);
        assert!(!yaml.trailing_comma);
        let js = Format::prettier(
            &prettier_values(
                "module.exports = {\n  printWidth: 90,\n  tabWidth: 4,\n  bracketSpacing: false,\n};\n",
            ),
            none,
        );
        assert_eq!(
            (js.width, js.indent.as_str(), js.bracket_spacing),
            (90, "    ", false)
        );
        let editor = parse_editorconfig(
            "root = true\n[*]\nmax_line_length = 110\nindent_style = tab\n[*.md]\nmax_line_length = off\n",
        );
        let defaults = Format::prettier(&Value::Null, editor);
        assert_eq!((defaults.width, defaults.indent.as_str()), (110, "\t"));
    }

    #[test]
    fn named_import_wraps_by_width() {
        let f = Format {
            formatter: true,
            width: 80,
            ..Format::default()
        };
        let names = [
            "alphaValue",
            "betaValue",
            "gammaValue",
            "deltaValue",
            "epsilonValue",
        ];
        assert_eq!(
            f.named_import("import ", &names, " from './helpers';"),
            "import {\n  alphaValue,\n  betaValue,\n  gammaValue,\n  deltaValue,\n  epsilonValue,\n} from './helpers';"
        );
        assert_eq!(
            f.named_import("import ", &names[..2], " from './helpers';"),
            "import { alphaValue, betaValue } from './helpers';"
        );
        let wide = Format { width: 140, ..f };
        assert_eq!(
            wide.named_import("import ", &names, " from './helpers';")
                .lines()
                .count(),
            1
        );
    }
}
