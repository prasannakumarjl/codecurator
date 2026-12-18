//! Folder summaries (DESIGN §5.4): one short Markdown page per folder, built from the codebase map, so an
//! agent learns what a folder is for, who uses it and what it needs without opening its files.

use std::collections::{BTreeMap, BTreeSet};

use crate::map::FileMap;
use crate::unused::package_of;

fn folder_of(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(d, _)| d)
}

fn kind_name(m: &FileMap) -> String {
    m.kind
        .and_then(|k| serde_json::to_value(k).ok())
        .and_then(|v| v.as_str().map(str::to_owned))
        .map(|k| if k == "generic" { "module".into() } else { k })
        .unwrap_or_else(|| "module".into())
}

fn top_counts(counts: &BTreeMap<String, usize>, n: usize) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = counts.iter().map(|(k, c)| (k.clone(), *c)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

fn names(items: &[String], max: usize) -> String {
    let mut shown: Vec<String> = items.iter().take(max).map(|i| format!("`{i}`")).collect();
    if items.len() > max {
        shown.push(format!("+{} more", items.len() - max));
    }
    shown.join(", ")
}

/// Summary per folder that holds files (key `""` is the project root), from a linked map.
/// `external(file, specifier)`: the import is a package, not a project file (aliases resolve to files).
pub fn folder_summaries(
    map: &BTreeMap<String, FileMap>,
    external: impl Fn(&str, &str) -> bool,
) -> BTreeMap<String, String> {
    let mut by_folder: BTreeMap<&str, Vec<(&String, &FileMap)>> = BTreeMap::new();
    for (file, m) in map {
        by_folder.entry(folder_of(file)).or_default().push((file, m));
    }
    let folders: BTreeSet<&str> = by_folder.keys().copied().collect();
    // Where each file's imports land: folder → folders it imports from (from `used_by` reversed).
    let mut depends: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    let mut users: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    for (file, m) in map {
        let here = folder_of(file);
        for user in &m.used_by {
            let there = folder_of(user);
            if there != here {
                *users
                    .entry(here)
                    .or_default()
                    .entry(there.to_owned())
                    .or_default() += 1;
                *depends
                    .entry(there)
                    .or_default()
                    .entry(here.to_owned())
                    .or_default() += 1;
            }
        }
    }
    let mut out = BTreeMap::new();
    for (folder, files) in &by_folder {
        let title = if folder.is_empty() {
            "(project root)"
        } else {
            folder
        };
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut components = Vec::new();
        let mut hooks = Vec::new();
        let mut packages: BTreeMap<String, usize> = BTreeMap::new();
        let mut lines = 0;
        for (file, m) in files {
            *kinds.entry(kind_name(m)).or_default() += 1;
            components.extend(m.components.iter().cloned());
            hooks.extend(m.hooks.iter().cloned());
            lines += m.lines;
            for spec in &m.imports {
                if let Some(p) = package_of(spec).filter(|_| external(file, spec)) {
                    *packages.entry(p.to_owned()).or_default() += 1;
                }
            }
        }
        components.sort();
        components.dedup();
        hooks.sort();
        hooks.dedup();
        let kinds_line = top_counts(&kinds, 6)
            .iter()
            .map(|(k, c)| format!("{c} {k}{}", if *c > 1 && !k.ends_with('s') { "s" } else { "" }))
            .collect::<Vec<_>>()
            .join(", ");
        let mut s = format!(
            "# {title}\n\n{} file{}, {lines} lines: {kinds_line}.\n",
            files.len(),
            if files.len() == 1 { "" } else { "s" }
        );
        if !components.is_empty() {
            s.push_str(&format!("\nComponents: {}.\n", names(&components, 12)));
        }
        if !hooks.is_empty() {
            s.push_str(&format!("\nHooks: {}.\n", names(&hooks, 12)));
        }
        let fmt_folders = |m: Option<&BTreeMap<String, usize>>| {
            m.map(|m| {
                top_counts(m, 6)
                    .iter()
                    .map(|(f, c)| format!("`{}` ({c})", if f.is_empty() { "." } else { f }))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
        };
        let used_by = fmt_folders(users.get(folder));
        s.push_str(&format!(
            "\nUsed by: {}.\n",
            if used_by.is_empty() {
                "nothing outside this folder (an entry point, or unused)".into()
            } else {
                used_by
            }
        ));
        let deps = fmt_folders(depends.get(folder));
        if !deps.is_empty() {
            s.push_str(&format!("\nDepends on: {deps}.\n"));
        }
        if !packages.is_empty() {
            let p = top_counts(&packages, 8)
                .iter()
                .map(|(p, _)| format!("`{p}`"))
                .collect::<Vec<_>>();
            s.push_str(&format!("\nPackages: {}.\n", p.join(", ")));
        }
        let mut largest: Vec<&(&String, &FileMap)> = files.iter().collect();
        largest.sort_by(|a, b| b.1.lines.cmp(&a.1.lines).then(a.0.cmp(b.0)));
        s.push_str("\nFiles:\n");
        for (file, m) in largest.iter().take(10) {
            let name = file.rsplit('/').next().unwrap_or(file);
            let mut what: Vec<String> = Vec::new();
            if !m.components.is_empty() {
                what.push(names(&m.components, 3));
            } else if !m.hooks.is_empty() {
                what.push(names(&m.hooks, 3));
            } else if !m.exports.is_empty() {
                what.push(names(&m.exports, 3));
            }
            let what = if what.is_empty() {
                String::new()
            } else {
                format!(": {}", what.join(""))
            };
            s.push_str(&format!(
                "- `{name}` ({}, {} lines){what}\n",
                kind_name(m),
                m.lines
            ));
        }
        if files.len() > 10 {
            s.push_str(&format!("- +{} more\n", files.len() - 10));
        }
        let prefix = if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        };
        let subs: Vec<String> = folders
            .iter()
            .filter(|f| f.starts_with(&prefix) && **f != *folder && !f[prefix.len()..].contains('/'))
            .map(|f| f[prefix.len()..].to_owned())
            .collect();
        if !subs.is_empty() {
            s.push_str(&format!("\nSubfolders: {}.\n", names(&subs, 20)));
        }
        out.insert((*folder).to_owned(), s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn summarises_a_folder() {
        let mut map = BTreeMap::new();
        let files = [
            (
                "src/ui/Card.tsx",
                "import {View} from 'react-native';\nexport function Card() { return <View />; }\n",
            ),
            (
                "src/ui/useCard.ts",
                "import {useState} from 'react';\nexport function useCard() { return useState(0); }\n",
            ),
            (
                "src/screens/Home.tsx",
                "import {Card} from '../ui/Card';\nexport function Home() { return <Card />; }\n",
            ),
        ];
        for (p, s) in files {
            map.insert(p.to_owned(), crate::map::file_map(Path::new(p), s).unwrap());
        }
        crate::map::link(&mut map, &[]);
        let s = folder_summaries(&map, |_, _| true);
        let ui = &s["src/ui"];
        assert!(ui.starts_with("# src/ui\n\n2 files, 4 lines"), "{ui}");
        assert!(ui.contains("Components: `Card`."), "{ui}");
        assert!(ui.contains("Hooks: `useCard`."), "{ui}");
        assert!(ui.contains("Used by: `src/screens` (1)."), "{ui}");
        assert!(ui.contains("Packages: `react`, `react-native`."), "{ui}");
        assert!(
            s["src/screens"].contains("Depends on: `src/ui` (1)."),
            "{}",
            s["src/screens"]
        );
    }
}
