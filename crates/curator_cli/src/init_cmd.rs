//! `curator init`: write a starting `curator.config.json` (DESIGN §12, §14.3).

use std::path::Path;

use anyhow::{Result, bail};
use serde_json::Value;

/// npm packages → built-in preset names (DESIGN §6.2). Several packages may name one preset.
const NPM: &[(&str, &str)] = &[
    ("react", "react"),
    ("react-native", "react-native"),
    ("expo", "expo"),
    ("next", "next"),
    ("@remix-run/react", "remix"),
    ("react-redux", "react-redux"),
    ("@reduxjs/toolkit", "redux-toolkit"),
    ("zustand", "zustand"),
    ("@tanstack/react-query", "react-query"),
    ("react-query", "react-query"),
    ("jest", "jest"),
    ("vitest", "vitest"),
    ("storybook", "storybook"),
    ("@storybook/react", "storybook"),
    ("vue", "vue"),
    ("svelte", "svelte"),
    ("@angular/core", "angular"),
];

/// Built-in presets for the project in `dir`, in a stable order.
pub fn detect(dir: &Path) -> Vec<&'static str> {
    let mut found = Vec::new();
    if let Ok(text) = std::fs::read_to_string(dir.join("package.json"))
        && let Ok(pkg) = serde_json::from_str::<Value>(&text)
    {
        let has = |name: &str| {
            ["dependencies", "devDependencies", "peerDependencies"]
                .iter()
                .any(|k| pkg.get(k).and_then(|d| d.get(name)).is_some())
        };
        for (package, preset) in NPM {
            if has(package) && !found.contains(preset) {
                found.push(*preset);
            }
        }
    }
    if dir.join("pubspec.yaml").is_file() {
        found.push("flutter");
    }
    let mentions =
        |file: &str, word: &str| std::fs::read_to_string(dir.join(file)).is_ok_and(|t| t.contains(word));
    if ["app/build.gradle.kts", "app/build.gradle", "build.gradle.kts"]
        .iter()
        .any(|f| mentions(f, "compose"))
    {
        found.push("compose");
    }
    let swift = dir.join("Package.swift").is_file()
        || std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .any(|e| e.path().extension().is_some_and(|x| x == "xcodeproj"))
            })
            .unwrap_or(false);
    if swift {
        found.push("swiftui");
    }
    found
}

/// The configuration text for `dir`, with `base` as the branch to compare with.
pub fn config_text(presets: &[&str], base: &str) -> String {
    let presets = presets
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"{{
  // Curator: https://github.com/prasannakumarjl/codecurator — every key is optional.
  // Detected stack (Curator recognises these by itself; listed for readers). Shared presets and packs:
  // "preset": ["@acme/curator-config"], "packs": ["curator-pack-mobx"] (docs/packs.md).
  "preset": [{presets}],

  // `curator` without paths curates files changed on this branch ("changed"), staged files ("staged")
  // or every file ("all"). `--all` or naming paths always covers everything you name.
  "scope": "changed",
  "base": "{base}",

  "organise": {{
    "onUnsafeMove": "hoist"   // hoist | skip | error
    // "sections": {{ "handlers": {{ "hooks": ["useYourHook"] }} }}
  }},
  "clean": {{
    "level": "safe"           // off | report | safe | aggressive
  }},
  "ignore": []
}}
"#
    )
}

pub fn init_cmd(dir: &Path, base: Option<String>) -> Result<()> {
    for name in curator_core::config::CONFIG_FILES {
        let existing = dir.join(name);
        if existing.is_file() {
            bail!("{} already exists: edit it instead", existing.display());
        }
    }
    let in_package = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.get("curator").is_some());
    if in_package {
        bail!("package.json already has a \"curator\" key: edit it instead");
    }
    let presets = detect(dir);
    let base = base.unwrap_or_else(|| super::default_base().unwrap_or_else(|| "main".to_owned()));
    let path = dir.join("curator.config.json");
    std::fs::write(&path, config_text(&presets, &base))?;
    let detected = if presets.is_empty() {
        "no known stack".to_owned()
    } else {
        presets.join(", ")
    };
    println!(
        "wrote {} ({detected}; scope changed, base {base})",
        path.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn written_config_parses() {
        let text = super::config_text(&["react-native", "zustand"], "develop");
        let c = curator_core::Config::parse(std::path::Path::new("/r/curator.config.json"), &text).unwrap();
        assert_eq!(c.section("scope").and_then(|v| v.as_str()), Some("changed"));
        assert_eq!(c.section("base").and_then(|v| v.as_str()), Some("develop"));
    }
}
