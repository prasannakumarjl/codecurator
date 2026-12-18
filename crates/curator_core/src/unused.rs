//! Project-wide unused code (DESIGN §5.2, report only): exports no file imports, files nothing imports, and
//! `dependencies` no file imports. Names flow through barrels (`export * from`, `export {a} from`), and
//! `import * as x`, `import('…')` and `require('…')` use every export of their target.
//!
//! Entry points are never unused: [`is_entry`] (`App`, `main`, configs, tests, stories, mocks, `.d.ts`, scripts,
//! top-level files) plus what the caller knows about the project (package entries, framework route folders,
//! the `entries` globs of the config).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use serde::Serialize;

use crate::parse::{ParseOutcome, parse_check, source_type_for};

/// What a file takes from a module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Use {
    Name(String),
    /// Every export (`import * as`, dynamic import, `require`).
    All,
}

#[derive(Debug, Clone, Default)]
pub struct ModuleFacts {
    /// Names this file exports itself (`default` for a default export).
    pub exports: BTreeSet<String>,
    /// `export {a as b} from './x'`: (specifier, imported `a` or `*`, exported `b`).
    pub reexports: Vec<(String, String, String)>,
    /// `export * from './x'`.
    pub stars: Vec<String>,
    /// (specifier, what is used). Side-effect imports use nothing but still make the file used.
    pub imports: Vec<(String, Option<Use>)>,
}

#[derive(Default)]
struct Dynamic(Vec<String>);

impl<'a> Visit<'a> for Dynamic {
    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(s) = &it.source {
            self.0.push(s.value.display().to_string());
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let is_require = matches!(&it.callee, Expression::Identifier(i) if i.name == "require")
            || matches!(&it.callee, Expression::StaticMemberExpression(m)
                if m.property.name == "requireActual" || m.property.name == "mock");
        if is_require && let Some(Argument::StringLiteral(s)) = it.arguments.first() {
            self.0.push(s.value.display().to_string());
        }
        walk::walk_call_expression(self, it);
    }
}

/// Facts of one JS / TS file, or `None` when it does not parse.
pub fn module_facts(path: &Path, source: &str) -> Option<ModuleFacts> {
    if !matches!(parse_check(path, source), ParseOutcome::Ok { .. }) {
        return None;
    }
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, source_type_for(path)?)
        .parse()
        .program;
    let mut f = ModuleFacts::default();
    for stmt in &program.body {
        match stmt {
            Statement::ImportDeclaration(i) => {
                let spec = i.source.value.display().to_string();
                match &i.specifiers {
                    None => f.imports.push((spec, None)),
                    Some(specs) if specs.is_empty() => f.imports.push((spec, None)),
                    Some(specs) => {
                        for s in specs {
                            let u = match s {
                                ImportDeclarationSpecifier::ImportSpecifier(n) => {
                                    Use::Name(n.imported.name().to_string())
                                }
                                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => {
                                    Use::Name("default".into())
                                }
                                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => Use::All,
                            };
                            f.imports.push((spec.clone(), Some(u)));
                        }
                    }
                }
            }
            Statement::ExportDeclaration(e) => {
                let mut names = Vec::new();
                export_names(&e.declaration, &mut names);
                f.exports.extend(names);
            }
            Statement::ExportNamedDeclaration(e) => {
                f.exports
                    .extend(e.specifiers.iter().map(|s| s.exported.name().to_string()));
            }
            Statement::ExportFromDeclaration(e) => {
                let spec = e.source.value.display().to_string();
                for s in &e.specifiers {
                    f.reexports.push((
                        spec.clone(),
                        s.local.name().to_string(),
                        s.exported.name().to_string(),
                    ));
                }
            }
            Statement::ExportAllDeclaration(e) => {
                let spec = e.source.value.display().to_string();
                match &e.exported {
                    Some(name) => f.reexports.push((spec, "*".into(), name.name().to_string())),
                    None => f.stars.push(spec),
                }
            }
            Statement::ExportDefaultDeclaration(_) => {
                f.exports.insert("default".into());
            }
            _ => {}
        }
    }
    let mut dynamic = Dynamic::default();
    dynamic.visit_program(&program);
    f.imports
        .extend(dynamic.0.into_iter().map(|s| (s, Some(Use::All))));
    Some(f)
}

fn export_names(d: &Declaration, out: &mut Vec<String>) {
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

/// Files a framework or tool loads by name, so nothing imports them.
pub fn is_entry(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name.split('.').next().unwrap_or(name);
    let dirs: Vec<&str> = rel.split('/').collect();
    let in_dir = |d: &str| dirs[..dirs.len() - 1].contains(&d);
    name.ends_with(".d.ts")
        || name.contains(".config.")
        || name.contains(".test.")
        || name.contains(".spec.")
        || name.contains(".stories.")
        || name.contains(".setup.")
        || [
            "__tests__",
            "__mocks__",
            "__fixtures__",
            "e2e",
            "__e2e__",
            "detox",
            "scripts",
            "bin",
            "storybook",
            ".storybook",
            "fixtures",
            "playwright",
        ]
        .iter()
        .any(|d| in_dir(d))
        || matches!(
            stem,
            "App" | "main" | "entry" | "bin" | "sw" | "service-worker" | "setupTests" | "setup"
        )
        || dirs.len() == 1
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unused {
    /// File → exports nothing imports (the file itself is used).
    pub exports: BTreeMap<String, Vec<String>>,
    /// Files nothing imports (not entry points).
    pub files: Vec<String>,
}

/// Unused exports and files of `facts` (keyed by project-relative path). `resolve(from, spec)` gives the
/// project files an import points to; `entry(rel)` marks files loaded by name.
pub fn analyze(
    facts: &BTreeMap<String, ModuleFacts>,
    resolve: impl Fn(&str, &str) -> Vec<String>,
    entry: impl Fn(&str) -> bool,
) -> Unused {
    let mut used: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut all_used: BTreeSet<&str> = BTreeSet::new();
    let mut imported: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<(String, Use)> = VecDeque::new();
    for (from, f) in facts {
        let specs = f
            .imports
            .iter()
            .map(|(s, u)| (s, u.clone()))
            .chain(f.reexports.iter().map(|(s, _, _)| (s, None)))
            .chain(f.stars.iter().map(|s| (s, None)));
        for (spec, u) in specs {
            for to in resolve(from, spec) {
                if to == *from {
                    continue;
                }
                imported.insert(to.clone());
                if let Some(u) = &u {
                    queue.push_back((to, u.clone()));
                }
            }
        }
    }
    // Entry files: everything they export is used (routes, configs, the app root, a published package).
    // An entry that project files import (a workspace package's index) passes on only what they import.
    for rel in facts.keys() {
        if entry(rel) && !imported.contains(rel) {
            queue.push_back((rel.clone(), Use::All));
        }
    }
    let mut seen: BTreeSet<(String, Use)> = BTreeSet::new();
    while let Some((file, u)) = queue.pop_front() {
        if !seen.insert((file.clone(), u.clone())) {
            continue;
        }
        let Some((key, f)) = facts.get_key_value(&file) else {
            continue;
        };
        match &u {
            Use::All => {
                all_used.insert(key);
                for (spec, imported_name, _) in &f.reexports {
                    let next = if imported_name == "*" {
                        Use::All
                    } else {
                        Use::Name(imported_name.clone())
                    };
                    for to in resolve(&file, spec) {
                        queue.push_back((to, next.clone()));
                    }
                }
                for spec in &f.stars {
                    for to in resolve(&file, spec) {
                        queue.push_back((to, Use::All));
                    }
                }
            }
            Use::Name(n) => {
                used.entry(key).or_default().insert(n.clone());
                let mut through = false;
                for (spec, imported_name, exported) in &f.reexports {
                    if exported == n {
                        through = true;
                        let next = if imported_name == "*" {
                            Use::All
                        } else {
                            Use::Name(imported_name.clone())
                        };
                        for to in resolve(&file, spec) {
                            queue.push_back((to, next.clone()));
                        }
                    }
                }
                if !through && !f.exports.contains(n) && n != "default" {
                    for spec in &f.stars {
                        for to in resolve(&file, spec) {
                            queue.push_back((to, Use::Name(n.clone())));
                        }
                    }
                }
            }
        }
    }
    let mut out = Unused::default();
    for (rel, f) in facts {
        if entry(rel) {
            continue;
        }
        if !imported.contains(rel) {
            out.files.push(rel.clone());
            continue;
        }
        if all_used.contains(rel.as_str()) {
            continue;
        }
        let names = used.get(rel.as_str());
        let mut dead: Vec<String> = f
            .exports
            .iter()
            .chain(f.reexports.iter().map(|(_, _, e)| e))
            .filter(|e| !names.is_some_and(|n| n.contains(*e)))
            .cloned()
            .collect();
        dead.sort();
        dead.dedup();
        if !dead.is_empty() {
            out.exports.insert(rel.clone(), dead);
        }
    }
    out
}

/// Package name of a bare specifier: `@scope/pkg/sub` → `@scope/pkg`, `pkg/sub` → `pkg`; relative,
/// absolute, `node:` and `#` specifiers give `None`.
pub fn package_of(spec: &str) -> Option<&str> {
    if spec.starts_with(['.', '/', '#', '~']) || spec.starts_with("node:") || spec.is_empty() {
        return None;
    }
    let mut parts = spec.splitn(3, '/');
    let first = parts.next()?;
    if first.starts_with('@') {
        let second = parts.next()?;
        Some(&spec[..first.len() + 1 + second.len()])
    } else {
        Some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(files: &[(&str, &str)]) -> BTreeMap<String, ModuleFacts> {
        files
            .iter()
            .map(|(p, s)| ((*p).to_owned(), module_facts(Path::new(p), s).unwrap()))
            .collect()
    }

    fn resolver(files: &BTreeMap<String, ModuleFacts>) -> impl Fn(&str, &str) -> Vec<String> + '_ {
        move |from: &str, spec: &str| {
            if !spec.starts_with('.') {
                return vec![];
            }
            let dir = Path::new(from).parent().unwrap();
            let joined = dir.join(spec);
            let mut norm = std::path::PathBuf::new();
            for c in joined.components() {
                match c {
                    std::path::Component::ParentDir => {
                        norm.pop();
                    }
                    std::path::Component::CurDir => {}
                    o => norm.push(o),
                }
            }
            let s = norm.to_string_lossy().replace('\\', "/");
            ["ts", "tsx"]
                .iter()
                .flat_map(|e| [format!("{s}.{e}"), format!("{s}/index.{e}")])
                .filter(|c| files.contains_key(c))
                .collect()
        }
    }

    #[test]
    fn exports_through_barrels() {
        let f = facts(&[
            (
                "src/App.tsx",
                "import {Button, used} from './ui';\nimport * as all from './all';\nimport('./lazy');\nexport default function App() {}\n",
            ),
            (
                "src/ui/index.ts",
                "export * from './Button';\nexport {helper as used} from './helpers';\n",
            ),
            (
                "src/ui/Button.tsx",
                "export const Button = 1;\nexport const Unused = 2;\n",
            ),
            (
                "src/ui/helpers.ts",
                "export const helper = 1;\nexport const other = 2;\n",
            ),
            ("src/all.ts", "export const a = 1;\n"),
            ("src/lazy.ts", "export const l = 1;\n"),
            ("src/orphan.ts", "export const o = 1;\n"),
        ]);
        let r = resolver(&f);
        let u = analyze(&f, &r, |p| p.ends_with("App.tsx"));
        assert_eq!(u.files, vec!["src/orphan.ts"]);
        let mut expected = BTreeMap::new();
        expected.insert("src/ui/Button.tsx".to_owned(), vec!["Unused".to_owned()]);
        expected.insert("src/ui/helpers.ts".to_owned(), vec!["other".to_owned()]);
        assert_eq!(u.exports, expected);
    }

    #[test]
    fn entries_and_packages() {
        assert!(is_entry("src/foo.test.ts"));
        assert!(is_entry("src/App.tsx"));
        assert!(is_entry("index.js"));
        assert!(!is_entry("src/components/Card.tsx"));
        assert!(!is_entry("src/app/components/Card.tsx"));
        assert_eq!(package_of("@scope/pkg/sub"), Some("@scope/pkg"));
        assert_eq!(package_of("lodash/get"), Some("lodash"));
        assert_eq!(package_of("./x"), None);
        assert_eq!(package_of("node:fs"), None);
    }
}
