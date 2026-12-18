//! Codebase map (DESIGN §5.4): per file its kind, exports, components, hooks and imports, so an agent
//! opens two files instead of searching twenty. Written to `.curator/map.json` (and `CODEMAP.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use serde::{Deserialize, Serialize};

use crate::module::{FileKind, detect_kind};
use crate::parse::{ParseOutcome, parse_check, source_type_for};
use crate::sections::is_hook_name;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMap {
    pub kind: Option<FileKind>,
    pub lines: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<String>,
    /// Custom hooks defined here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<String>,
    /// Hooks called here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses_hooks: Vec<String>,
    /// Module specifiers, as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<String>,
    /// Project files importing this one (relative imports only), filled in by [`link`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
}

#[derive(Default)]
struct HookCalls(BTreeSet<String>);

impl<'a> Visit<'a> for HookCalls {
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let name = match &it.callee {
            Expression::Identifier(i) => Some(i.name.to_string()),
            Expression::StaticMemberExpression(m) => Some(m.property.name.to_string()),
            _ => None,
        };
        if let Some(n) = name
            && is_hook_name(&n)
            && n != "use"
        {
            self.0.insert(n);
        }
        walk::walk_call_expression(self, it);
    }
}

fn declaration_exports(d: &Declaration, out: &mut Vec<String>) {
    match d {
        Declaration::VariableDeclaration(v) => {
            for d in &v.declarations {
                out.extend(d.id.get_binding_identifiers().iter().map(|b| b.name.to_string()));
            }
        }
        Declaration::FunctionDeclaration(f) => out.extend(f.id.iter().map(|i| i.name.to_string())),
        Declaration::ClassDeclaration(c) => out.extend(c.id.iter().map(|i| i.name.to_string())),
        Declaration::TSTypeAliasDeclaration(t) => out.push(t.id.name.to_string()),
        Declaration::TSInterfaceDeclaration(t) => out.push(t.id.name.to_string()),
        Declaration::TSEnumDeclaration(t) => out.push(t.id.name.to_string()),
        _ => {}
    }
}

/// Map entry of one file, or `None` when it is not JS / TS or does not parse.
pub fn file_map(path: &Path, source: &str) -> Option<FileMap> {
    if !matches!(parse_check(path, source), ParseOutcome::Ok { .. }) {
        return None;
    }
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type_for(path)?)
        .parse()
        .program;
    let mut m = FileMap {
        kind: Some(detect_kind(path, source, &program)),
        lines: source.lines().count(),
        ..Default::default()
    };
    let mut imports = BTreeSet::new();
    for stmt in &program.body {
        match stmt {
            Statement::ImportDeclaration(i) => {
                imports.insert(i.source.value.display().to_string());
            }
            Statement::ExportDeclaration(e) => declaration_exports(&e.declaration, &mut m.exports),
            Statement::ExportNamedDeclaration(e) => {
                m.exports
                    .extend(e.specifiers.iter().map(|s| s.exported.name().to_string()));
            }
            Statement::ExportFromDeclaration(e) => {
                imports.insert(e.source.value.display().to_string());
                m.exports
                    .extend(e.specifiers.iter().map(|s| s.exported.name().to_string()));
            }
            Statement::ExportAllDeclaration(e) => {
                imports.insert(e.source.value.display().to_string());
                m.exports.push(format!("* from {}", e.source.value.display()));
            }
            Statement::ExportDefaultDeclaration(_) => m.exports.push("default".into()),
            _ => {}
        }
    }
    m.imports = imports.into_iter().collect();
    for t in crate::organise::find_targets(&program) {
        if is_hook_name(&t.name) {
            m.hooks.push(t.name);
        } else {
            m.components.push(t.name);
        }
    }
    m.components.dedup();
    m.hooks.dedup();
    let mut calls = HookCalls::default();
    calls.visit_program(&program);
    m.uses_hooks = calls.0.into_iter().filter(|h| !m.hooks.contains(h)).collect();
    Some(m)
}

const EXTENSIONS: [&str; 6] = ["ts", "tsx", "js", "jsx", "mjs", "cjs"];
const PLATFORMS: [&str; 4] = ["native", "ios", "android", "web"];

/// The project files an import points to: relative imports, and aliases given as (specifier prefix,
/// project-relative target prefix) pairs from tsconfig `paths`. Every match: React Native picks the
/// `.ios` / `.android` / `.native` / `.web` variant at build time.
pub fn resolve(
    from: &str,
    spec: &str,
    files: &BTreeSet<String>,
    aliases: &[(String, String)],
) -> Vec<String> {
    let base = if spec.starts_with('.') {
        Path::new(from).parent().unwrap_or(Path::new("")).join(spec)
    } else {
        let Some((prefix, target)) = aliases
            .iter()
            .filter(|(p, _)| spec == p || (p.ends_with('/') && spec.starts_with(p.as_str())))
            .max_by_key(|(p, _)| p.len())
        else {
            return vec![];
        };
        PathBuf::from(format!("{target}{}", &spec[prefix.len()..]))
    };
    let mut norm = PathBuf::new();
    for c in base.components() {
        match c {
            std::path::Component::ParentDir => {
                norm.pop();
            }
            std::path::Component::CurDir => {}
            other => norm.push(other),
        }
    }
    let s = norm.to_string_lossy().replace('\\', "/");
    if files.contains(&s) {
        return vec![s];
    }
    // ESM-style TypeScript imports name the emitted file: `./routes/index.js` is `./routes/index.ts`.
    let s = [".js", ".jsx", ".mjs", ".cjs"]
        .iter()
        .find_map(|e| s.strip_suffix(e))
        .map_or(s.clone(), str::to_owned);
    for stem in [s.clone(), format!("{s}/index")] {
        let mut found = Vec::new();
        for e in EXTENSIONS {
            for c in std::iter::once(format!("{stem}.{e}"))
                .chain(PLATFORMS.iter().map(|p| format!("{stem}.{p}.{e}")))
            {
                if files.contains(&c) {
                    found.push(c);
                }
            }
        }
        if !found.is_empty() {
            return found;
        }
    }
    vec![]
}

/// Fill in `used_by` from relative imports and tsconfig aliases.
pub fn link(map: &mut BTreeMap<String, FileMap>, aliases: &[(String, String)]) {
    let files: BTreeSet<String> = map.keys().cloned().collect();
    link_with(map, |from, spec| resolve(from, spec, &files, aliases));
}

/// Fill in `used_by` with a resolver (`from`, specifier) → project files.
pub fn link_with(map: &mut BTreeMap<String, FileMap>, resolve: impl Fn(&str, &str) -> Vec<String>) {
    let mut used_by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (from, m) in map.iter() {
        for spec in &m.imports {
            for to in resolve(from, spec) {
                if to != *from {
                    used_by.entry(to).or_default().insert(from.clone());
                }
            }
        }
    }
    for (file, m) in map.iter_mut() {
        m.used_by = used_by
            .remove(file)
            .map(|s| s.into_iter().collect())
            .unwrap_or_default();
    }
}

fn list(label: &str, items: &[String], max: usize) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut shown: Vec<String> = items.iter().take(max).map(|i| format!("`{i}`")).collect();
    if items.len() > max {
        shown.push(format!("+{}", items.len() - max));
    }
    Some(format!("{label} {}", shown.join(", ")))
}

/// `CODEMAP.md`: one line per file, grouped by folder.
pub fn markdown(map: &BTreeMap<String, FileMap>) -> String {
    let mut out = String::from(
        "# Code map\n\nGenerated by `curator map`: per file its kind, components, hooks, exports and who imports it.\n",
    );
    let mut folder = None::<String>;
    for (file, m) in map {
        let (dir, name) = file.rsplit_once('/').unwrap_or((".", file.as_str()));
        if folder.as_deref() != Some(dir) {
            out.push_str(&format!("\n## {dir}\n\n"));
            folder = Some(dir.to_owned());
        }
        let kind = m
            .kind
            .and_then(|k| serde_json::to_value(k).ok())
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let parts: Vec<String> = [
            list("components", &m.components, 6),
            list("hooks", &m.hooks, 6),
            list("exports", &m.exports, 6),
            list(
                "used by",
                &m.used_by
                    .iter()
                    .map(|u| u.rsplit('/').next().unwrap_or(u).to_owned())
                    .collect::<Vec<_>>(),
                4,
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        let kind = if kind == "generic" {
            String::new()
        } else {
            format!(" ({kind})")
        };
        out.push_str(&format!("- `{name}`{kind}, {} lines", m.lines));
        if !parts.is_empty() {
            out.push_str(&format!(": {}", parts.join("; ")));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_and_links() {
        let card = "import {useState} from 'react';\nimport {useOrders} from '#/hooks/useOrders';\nexport type CardProps = {id: string};\nexport function Card(p: CardProps) {\n  const [o] = useState(0);\n  const orders = useOrders();\n  return <div />;\n}\nexport default Card;\n";
        let hook = "import {useQuery} from '@tanstack/react-query';\nexport function useOrders() {\n  return useQuery({queryKey: ['o']});\n}\n";
        let mut map = BTreeMap::new();
        map.insert(
            "src/ui/Card.tsx".to_owned(),
            file_map(Path::new("src/ui/Card.tsx"), card).unwrap(),
        );
        map.insert(
            "src/hooks/useOrders.ts".to_owned(),
            file_map(Path::new("src/hooks/useOrders.ts"), hook).unwrap(),
        );
        for (f, src) in [
            ("src/ui/Row.ios.tsx", "export const Row = 1;\n"),
            ("src/ui/Row.android.tsx", "export const Row = 2;\n"),
            ("src/ui/List.tsx", "import {Row} from './Row';\n"),
        ] {
            map.insert(f.to_owned(), file_map(Path::new(f), src).unwrap());
        }
        link(&mut map, &[("#/".into(), "src/".into())]);
        assert_eq!(map["src/ui/Row.ios.tsx"].used_by, vec!["src/ui/List.tsx"]);
        assert_eq!(map["src/ui/Row.android.tsx"].used_by, vec!["src/ui/List.tsx"]);
        let c = &map["src/ui/Card.tsx"];
        assert_eq!(c.components, vec!["Card"]);
        assert_eq!(c.exports, vec!["CardProps", "Card", "default"]);
        assert_eq!(c.uses_hooks, vec!["useOrders", "useState"]);
        let h = &map["src/hooks/useOrders.ts"];
        assert_eq!(h.hooks, vec!["useOrders"]);
        assert_eq!(h.uses_hooks, vec!["useQuery"]);
        assert_eq!(h.used_by, vec!["src/ui/Card.tsx"]);
        let md = markdown(&map);
        assert!(md.contains("## src/hooks\n\n- `useOrders.ts`, 4 lines: hooks `useOrders`; exports `useOrders`; used by `Card.tsx`"), "{md}");
    }
}
