//! Native packs (DESIGN §8, waves v0.5 and later): Flutter widgets (Dart), SwiftUI views (Swift), Jetpack
//! Compose files and Kotlin classes, Python, Java and Go, parsed with tree-sitter.
//!
//! Only declarations whose order the language does not observe move:
//! - **Dart**: members of Flutter widget and `State` classes. Instance fields keep their relative order
//!   (initialisers run in declaration order); constructors, static members, getters and methods move.
//! - **Swift**: members of a top-level `struct … : View`. Stored properties keep their relative order unless
//!   the struct declares an `init` (the memberwise initialiser takes them in declaration order).
//! - **Kotlin**: top-level declarations of a file with `@Composable` functions. Top-level properties keep
//!   their relative order (they are initialised in file order); functions and types move. Class members:
//!   properties and `init` blocks (in their order), secondary constructors, methods, companion object,
//!   nested types.
//! - **Python**: class members. Statements that run when the class body runs (attributes, nested classes,
//!   `if` blocks) keep their relative order and come first; then `__new__` / `__init__`, other dunders,
//!   properties, class / static methods, public, private methods. A decorator outside a known list, or a
//!   statement that names a method, leaves the class unchanged; defs sharing a name stay together.
//! - **Java**: class members. Static fields and blocks, then instance fields and blocks (each in their
//!   order), constructors, methods (in their order), nested types. In test classes (JUnit 3/4/5, TestNG) the
//!   methods are: lifecycle methods in the order they run, tests (in their order), helpers.
//! - **Go**: top-level declarations. Constants, variables and `init` functions (each in their order), then
//!   each type followed by its `New…` constructors and its methods, then other functions.
//!
//! Tests follow one rule in every language: shared fields and fakes, lifecycle hooks in the order the runner
//! calls them, tests in their order, helpers. Python test classes and pytest modules, Kotlin and Swift test
//! classes (XCTest, Swift Testing), Go `_test.go` files and testify suites, Dart `flutter_test` blocks.
//!
//! Anything a pack does not recognise leaves its class (or file) unchanged. The result must parse without
//! errors and hold the same lines as the input, or the file is left unchanged.

use std::collections::BTreeMap;
use std::path::Path;

use oxc_span::Span;
use tree_sitter::{Node, Parser, Tree};

use crate::layout::{Spacing, apply_edits, build_chunks_for, leading_comments, rebuild_with, text};
use crate::options::Options;
use crate::organise::Organised;
use crate::report::{Finding, Severity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Native {
    Dart,
    Swift,
    Kotlin,
    Python,
    Java,
    Go,
}

pub fn native_kind(path: &Path) -> Option<Native> {
    match path.extension()?.to_str()? {
        "dart" => Some(Native::Dart),
        "swift" => Some(Native::Swift),
        "kt" => Some(Native::Kotlin),
        "py" => Some(Native::Python),
        "java" => Some(Native::Java),
        "go" => Some(Native::Go),
        _ => None,
    }
}

fn parse(lang: Native, source: &str) -> Option<Tree> {
    let language: tree_sitter::Language = match lang {
        Native::Dart => tree_sitter_dart::LANGUAGE.into(),
        Native::Swift => tree_sitter_swift::LANGUAGE.into(),
        Native::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
        Native::Python => tree_sitter_python::LANGUAGE.into(),
        Native::Java => tree_sitter_java::LANGUAGE.into(),
        Native::Go => tree_sitter_go::LANGUAGE.into(),
    };
    let mut parser = Parser::new();
    parser.set_language(&language).ok()?;
    parser.parse(source, None)
}

/// A declaration that may move: its group (`rank`), position inside the group (`sub`), and the member it
/// stays with (`anchor`: a Go method with its type, a Python setter with its getter; 0 for none).
struct Member {
    span: Span,
    rank: usize,
    sub: usize,
    anchor: usize,
}

impl Member {
    fn new(n: Node, rank: usize, sub: usize) -> Self {
        Member {
            span: span_of(n),
            rank,
            sub,
            anchor: 0,
        }
    }
}

/// Declarations sharing one container (a class body or a file), between `from` and `to`.
struct Target {
    from: u32,
    to: u32,
    members: Vec<Member>,
    /// Start of the declaration that holds them, for a `curator-ignore` comment above it.
    holder: u32,
    /// A file's top-level declarations: always a blank line between two made adjacent.
    file_level: bool,
}

fn span_of(n: Node) -> Span {
    Span::new(n.start_byte() as u32, n.end_byte() as u32)
}

fn node_text<'s>(source: &'s str, n: Node) -> &'s str {
    &source[n.byte_range()]
}

fn is_comment(n: Node) -> bool {
    n.kind().ends_with("comment")
}

fn named_children<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = n.walk();
    n.named_children(&mut cursor).collect()
}

fn children<'t>(n: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = n.walk();
    n.children(&mut cursor).collect()
}

fn child_of_kind<'t>(n: Node<'t>, kind: &str) -> Option<Node<'t>> {
    children(n).into_iter().find(|c| c.kind() == kind)
}

fn has_child(n: Node, kinds: &[&str]) -> bool {
    children(n).iter().any(|c| kinds.contains(&c.kind()))
}

fn comments(root: Node) -> Vec<Span> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    loop {
        let n = cursor.node();
        if is_comment(n) {
            out.push(span_of(n));
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

/// Cheap text test before parsing: could the file hold anything the pack organises?
fn may_apply(source: &str, lang: Native) -> bool {
    match lang {
        Native::Dart => {
            source
                .match_indices("extends ")
                .any(|(i, m)| dart::BASES.iter().any(|b| source[i + m.len()..].starts_with(b)))
                || (source.contains("main(") && (source.contains("setUp") || source.contains("tearDown")))
        }
        Native::Swift => source.contains("View") || source.contains("TestCase") || source.contains("@Test"),
        Native::Kotlin => {
            source.contains("@Composable") || source.contains("class ") || source.contains("object ")
        }
        Native::Python => source.contains("class ") || source.contains("def test"),
        Native::Java => source.contains("class "),
        Native::Go => source.contains("func ") || source.contains("type "),
    }
}

/// Organisation runs in passes; each pass's targets must not overlap. Class members first, then the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Members,
    /// Dart `flutter_test` blocks at one depth: `main()` is 0, a `group` in it 1, … (deepest first).
    Tests(u8),
    File,
}

fn targets(lang: Native, pass: Pass, root: Node, source: &str) -> Vec<Target> {
    match (lang, pass) {
        (Native::Dart, Pass::Members) => dart::targets(root, source),
        (Native::Dart, Pass::Tests(depth)) => dart::test_targets(root, source, depth),
        (Native::Swift, Pass::Members) => {
            let mut t = swift::targets(root, source);
            t.extend(swift::test_targets(root, source));
            t
        }
        (Native::Kotlin, Pass::Members) => kotlin::class_targets(root, source),
        (Native::Kotlin, Pass::File) => kotlin::targets(root, source),
        (Native::Python, Pass::Members) => python::targets(root, source),
        (Native::Python, Pass::File) => python::module_target(root, source),
        (Native::Java, Pass::Members) => java::targets(root, source),
        (Native::Go, Pass::File) => go::targets(root, source),
        _ => vec![],
    }
}

/// Organise one Dart, Swift or Kotlin file.
pub(crate) fn organise_native(source: &str, _options: &Options, lang: Native) -> Organised {
    if !may_apply(source, lang) {
        return Organised::unchanged(vec![]);
    }
    let Some(tree) = parse(lang, source) else {
        return Organised::unchanged(vec![]);
    };
    if tree.root_node().has_error() {
        return Organised::unchanged(vec![Finding::file(
            Severity::Info,
            "parse-error",
            "the grammar could not read every part of this file; left unchanged",
        )]);
    }
    if comments(tree.root_node())
        .iter()
        .any(|c| text(source, *c).contains("curator-ignore-file"))
    {
        return Organised::unchanged(vec![]);
    }
    drop(tree);
    let mut output = source.to_owned();
    let passes: &[Pass] = if lang == Native::Dart && source.contains("main(") {
        &[
            Pass::Members,
            Pass::Tests(3),
            Pass::Tests(2),
            Pass::Tests(1),
            Pass::Tests(0),
            Pass::File,
        ]
    } else {
        &[Pass::Members, Pass::File]
    };
    for &pass in passes {
        let Some(tree) = parse(lang, &output) else {
            break;
        };
        let root = tree.root_node();
        if root.has_error() {
            break;
        }
        let comments = comments(root);
        let edits: Vec<(Span, String)> = targets(lang, pass, root, &output)
            .iter()
            .filter(|t| {
                !leading_comments(&output, &comments, t.holder, None).any(|c| {
                    let t = text(&output, c);
                    t.contains("curator-ignore") && !t.contains("curator-ignore-file")
                })
            })
            .filter_map(|t| plan(&output, &comments, t, lang))
            .collect();
        if !edits.is_empty() {
            output = apply_edits(&output, edits);
        }
    }
    if output == source {
        return Organised::unchanged(vec![]);
    }
    let parses = parse(lang, &output).is_some_and(|t| !t.root_node().has_error());
    if !parses || !same_lines(source, &output) {
        return Organised::unchanged(vec![Finding::file(
            Severity::Error,
            "verify-failed",
            "the reordered file did not check out; left unchanged",
        )]);
    }
    Organised {
        output: Some(output),
        findings: vec![],
    }
}

/// For tests and tools: the file's non-empty lines, sorted, or `None` when it does not parse.
pub fn line_fingerprint(path: &Path, source: &str) -> Option<Vec<String>> {
    let tree = parse(native_kind(path)?, source)?;
    if tree.root_node().has_error() {
        return None;
    }
    let mut lines: Vec<String> = count_lines(source)
        .into_iter()
        .flat_map(|(l, n)| std::iter::repeat_n(l.to_owned(), n))
        .collect();
    lines.sort();
    Some(lines)
}

fn plan(source: &str, comments: &[Span], t: &Target, lang: Native) -> Option<(Span, String)> {
    let n = t.members.len();
    if n < 2 {
        return None;
    }
    let spans: Vec<Span> = t.members.iter().map(|m| m.span).collect();
    let chunks = build_chunks_for(source, comments, &spans, t.from, t.to);
    let all: Vec<usize> = (0..n).collect();
    let mut order = all.clone();
    order.sort_by_key(|&i| {
        let m = &t.members[i];
        (m.rank, m.sub, m.anchor, i)
    });
    if order == all {
        return None;
    }
    Some(rebuild_with(
        source,
        &chunks,
        &all,
        &order,
        &|i| t.members[i].rank,
        if t.file_level && lang == Native::Python {
            Spacing::Wide
        } else if t.file_level {
            Spacing::Always
        } else {
            Spacing::Blocks
        },
    ))
}

fn same_lines(a: &str, b: &str) -> bool {
    count_lines(a) == count_lines(b)
}

fn count_lines(s: &str) -> BTreeMap<&str, usize> {
    let mut m = BTreeMap::new();
    for l in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
        *m.entry(l).or_default() += 1;
    }
    m
}

/// Members of a class body (`{ … }`), each classified, or `None` when one is not recognised.
fn body_target(
    holder: Node,
    body: Node,
    classify: &dyn Fn(Node) -> Option<(usize, usize)>,
) -> Option<Target> {
    let members = named_children(body)
        .into_iter()
        .filter(|c| !is_comment(*c))
        .map(|c| classify(c).map(|(rank, sub)| Member::new(c, rank, sub)))
        .collect::<Option<Vec<_>>>()?;
    Some(Target {
        from: body.start_byte() as u32 + 1,
        to: (body.end_byte() as u32).saturating_sub(1),
        members,
        holder: holder.start_byte() as u32,
        file_level: false,
    })
}

/// `word` appears in `text` as a whole identifier.
fn mentions(text: &str, word: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(i, _)| {
        !text[..i].chars().next_back().is_some_and(is_word)
            && !text[i + word.len()..].chars().next().is_some_and(is_word)
    })
}

mod dart {
    use super::*;

    /// Base classes of Flutter widgets and their state (Flutter, Riverpod, flutter_hooks).
    pub(super) const BASES: &[&str] = &[
        "StatelessWidget",
        "StatefulWidget",
        "State",
        "ConsumerWidget",
        "ConsumerStatefulWidget",
        "ConsumerState",
        "HookWidget",
        "HookConsumerWidget",
        "StatefulHookWidget",
        "StatefulHookConsumerWidget",
    ];
    const LIFECYCLE: &[&str] = &[
        "initState",
        "didChangeDependencies",
        "didUpdateWidget",
        "reassemble",
        "activate",
        "deactivate",
        "dispose",
    ];
    const CONSTRUCTORS: &[&str] = &[
        "constructor_signature",
        "constant_constructor_signature",
        "factory_constructor_signature",
        "redirecting_factory_constructor_signature",
    ];

    // Groups, in order.
    const CONSTRUCTOR: usize = 0;
    const STATIC: usize = 1;
    const FIELD: usize = 2;
    const ACCESSOR: usize = 3;
    const CREATE_STATE: usize = 4;
    const LIFECYCLE_HOOK: usize = 5;
    const METHOD: usize = 6;
    const BUILD_HELPER: usize = 7;
    const BUILD: usize = 8;

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter(|c| c.kind() == "class_declaration")
            .filter(|c| {
                child_of_kind(*c, "superclass")
                    .and_then(|s| child_of_kind(s, "type"))
                    .and_then(|t| child_of_kind(t, "type_identifier"))
                    .is_some_and(|t| BASES.contains(&node_text(source, t)))
            })
            .filter_map(|c| {
                let body = child_of_kind(c, "class_body")?;
                body_target(c, body, &|m| member(m, source))
            })
            .collect()
    }

    // `flutter_test` / `package:test` block groups, in order: shared values and local functions (in their
    // order: Dart reads a local name only after its declaration), hooks in run order, tests and groups
    // (in their order).
    const T_SHARED: usize = 0;
    const T_HOOKS: usize = 1;
    const T_TESTS: usize = 2;
    const HOOKS: &[&str] = &["setUpAll", "setUp", "tearDown", "tearDownAll"];

    /// The function a statement calls (`setUp(() { … })` → `setUp`), with the call.
    fn called<'t>(n: Node<'t>, source: &'t str) -> Option<(&'t str, Node<'t>)> {
        if n.kind() != "expression_statement" {
            return None;
        }
        let call = child_of_kind(n, "call_expression")?;
        let f = call.child_by_field_name("function")?;
        (f.kind() == "identifier").then(|| (node_text(source, f), call))
    }

    fn is_test_call(name: &str) -> bool {
        name == "group" || name.starts_with("test") || name.ends_with("Test") || name.starts_with("patrol")
    }

    /// The block of the closure a call is given last (`group('x', () { … })`).
    fn closure_block<'t>(call: Node<'t>) -> Option<Node<'t>> {
        let args = child_of_kind(call, "arguments")?;
        let f = named_children(args)
            .into_iter()
            .rev()
            .find(|a| a.kind() == "function_expression")?;
        child_of_kind(f.child_by_field_name("body")?, "block")
    }

    pub(super) fn test_targets(root: Node, source: &str, depth: u8) -> Vec<Target> {
        let Some(main) = named_children(root).into_iter().find(|n| {
            n.kind() == "function_declaration"
                && n.child_by_field_name("signature")
                    .and_then(|s| s.child_by_field_name("name"))
                    .is_some_and(|id| node_text(source, id) == "main")
        }) else {
            return vec![];
        };
        let Some(block) = child_of_kind(main, "function_body").and_then(|b| child_of_kind(b, "block")) else {
            return vec![];
        };
        let mut level = vec![block];
        for _ in 0..depth {
            level = level
                .iter()
                .flat_map(|b| named_children(*b))
                .filter_map(|n| called(n, source).filter(|(f, _)| *f == "group"))
                .filter_map(|(_, call)| closure_block(call))
                .collect();
        }
        level
            .into_iter()
            .filter_map(|b| test_block(main, b, source))
            .collect()
    }

    fn test_block(holder: Node, block: Node, source: &str) -> Option<Target> {
        let nodes: Vec<Node> = named_children(block)
            .into_iter()
            .filter(|c| !is_comment(*c))
            .collect();
        let mut seen_test = false;
        let mut members = Vec::with_capacity(nodes.len());
        for (i, n) in nodes.iter().enumerate() {
            let (rank, sub) = match called(*n, source) {
                Some((f, _)) if HOOKS.contains(&f) => (T_HOOKS, HOOKS.iter().position(|h| *h == f)?),
                Some((f, _)) if is_test_call(f) => {
                    seen_test = true;
                    (T_TESTS, 0)
                }
                // Other calls run now (`TestWidgetsFlutterBinding.ensureInitialized()`): they may move
                // above hooks, never above a test or group (whose body also runs now).
                _ if n.kind() == "local_function_declaration" => (T_SHARED, 0),
                _ if matches!(n.kind(), "expression_statement" | "local_variable_declaration") => {
                    if seen_test && node_text(source, *n).contains('(') {
                        return None;
                    }
                    (T_SHARED, 0)
                }
                _ => return None,
            };
            let mut m = Member::new(*n, rank, sub);
            m.anchor = i;
            members.push(m);
        }
        Some(Target {
            from: block.start_byte() as u32 + 1,
            to: (block.end_byte() as u32).saturating_sub(1),
            members,
            holder: holder.start_byte() as u32,
            file_level: false,
        })
    }

    fn member(m: Node, source: &str) -> Option<(usize, usize)> {
        if m.kind() != "member_declaration" {
            return None;
        }
        let inner = named_children(m)
            .into_iter()
            .find(|c| matches!(c.kind(), "declaration" | "method_declaration"))?;
        if inner.kind() == "declaration" {
            return Some(if has_child(inner, CONSTRUCTORS) {
                (CONSTRUCTOR, 0)
            } else if has_child(inner, &["static"]) {
                (STATIC, 0)
            } else if has_child(inner, &["getter_signature", "setter_signature"]) {
                (ACCESSOR, 0)
            } else if has_child(inner, &["function_signature", "operator_signature"]) {
                (METHOD, 0)
            } else {
                (FIELD, 0)
            });
        }
        let sig = child_of_kind(inner, "method_signature")?;
        if has_child(sig, CONSTRUCTORS) {
            return Some((CONSTRUCTOR, 0));
        }
        if has_child(sig, &["static"]) {
            return Some((STATIC, 0));
        }
        if has_child(sig, &["getter_signature", "setter_signature"]) {
            return Some((ACCESSOR, 0));
        }
        let Some(f) = child_of_kind(sig, "function_signature") else {
            return has_child(sig, &["operator_signature"]).then_some((METHOD, 0));
        };
        let name = node_text(source, child_of_kind(f, "identifier")?);
        let returns = child_of_kind(f, "type").map_or("", |t| node_text(source, t));
        Some(if name == "createState" {
            (CREATE_STATE, 0)
        } else if let Some(i) = LIFECYCLE.iter().position(|l| *l == name) {
            (LIFECYCLE_HOOK, i)
        } else if name == "build" {
            (BUILD, 0)
        } else if name.trim_start_matches('_').starts_with("build") || returns.ends_with("Widget") {
            (BUILD_HELPER, 0)
        } else {
            (METHOD, 0)
        })
    }
}

mod swift {
    use super::*;

    const ENVIRONMENT: &[&str] = &["Environment", "EnvironmentObject"];
    const INPUT: &[&str] = &["Binding", "ObservedObject", "Bindable"];
    const STATE: &[&str] = &[
        "State",
        "StateObject",
        "FocusState",
        "AccessibilityFocusState",
        "AppStorage",
        "SceneStorage",
        "GestureState",
        "Namespace",
        "ScaledMetric",
        "Query",
        "FetchRequest",
        "SectionedFetchRequest",
    ];

    // Groups, in order.
    const TYPES: usize = 0;
    const STATIC: usize = 1;
    const ENV: usize = 2;
    const INPUTS: usize = 3;
    const STATE_GROUP: usize = 4;
    const STORED: usize = 5;
    const INIT: usize = 6;
    const BODY: usize = 7;
    const VIEWS: usize = 8;
    const COMPUTED: usize = 9;
    const FUNCTIONS: usize = 10;

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter(|c| c.kind() == "class_declaration" && has_child(*c, &["struct"]))
            .filter(|c| {
                children(*c)
                    .into_iter()
                    .filter(|s| s.kind() == "inheritance_specifier")
                    .any(|s| node_text(source, s).trim() == "View")
            })
            .filter_map(|c| {
                let body = child_of_kind(c, "class_body")?;
                let mut t = body_target(c, body, &|m| member(m, source).map(|r| (r, 0)))?;
                // No `init`: the memberwise initialiser takes stored properties in declaration order.
                if !t.members.iter().any(|m| m.rank == INIT) {
                    for m in &mut t.members {
                        if (ENV..=STORED).contains(&m.rank) {
                            m.rank = STORED;
                        }
                    }
                }
                Some(t)
            })
            .collect()
    }

    // Test class groups, in order: nested types (fakes), static members, stored and computed properties
    // (in their order), `init`, lifecycle in run order, tests (in their order), helpers.
    const T_TYPES: usize = 0;
    const T_STATIC: usize = 1;
    const T_PROPERTIES: usize = 2;
    const T_INIT: usize = 3;
    const T_LIFECYCLE: usize = 4;
    const T_TESTS: usize = 5;
    const T_HELPERS: usize = 6;

    /// XCTest case classes (`: XCTestCase`) and Swift Testing suites (`@Suite`, or `@Test` methods).
    pub(super) fn test_targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter(|c| c.kind() == "class_declaration")
            .filter_map(|c| {
                let body = child_of_kind(c, "class_body")?;
                let xctest = children(c)
                    .into_iter()
                    .filter(|s| s.kind() == "inheritance_specifier")
                    .any(|s| node_text(source, s).trim().ends_with("TestCase"));
                let suite = attributes(c, source).contains(&"Suite")
                    || named_children(body).into_iter().any(|m| {
                        m.kind() == "function_declaration" && attributes(m, source).contains(&"Test")
                    });
                if !xctest && !suite {
                    return None;
                }
                body_target(c, body, &|m| test_member(m, source, xctest))
            })
            .collect()
    }

    /// Attribute names of a declaration (`@Test(.tags(.x))` → `Test`).
    fn attributes<'s>(n: Node, source: &'s str) -> Vec<&'s str> {
        child_of_kind(n, "modifiers")
            .map(|m| {
                children(m)
                    .into_iter()
                    .filter(|a| a.kind() == "attribute")
                    .map(|a| {
                        node_text(source, a)
                            .trim_start_matches('@')
                            .split(|c: char| c == '(' || c.is_whitespace())
                            .next()
                            .unwrap_or("")
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn test_member(n: Node, source: &str, xctest: bool) -> Option<(usize, usize)> {
        Some(match n.kind() {
            "class_declaration" | "protocol_declaration" | "typealias_declaration" => (T_TYPES, 0),
            "property_declaration" if is_static(n, source) => (T_STATIC, 0),
            "property_declaration" => (T_PROPERTIES, 0),
            // Swift Testing makes an instance per test: `init` runs before it, `deinit` after.
            "init_declaration" => (T_INIT, 0),
            "deinit_declaration" => (T_LIFECYCLE, 4),
            "subscript_declaration" => (T_HELPERS, 0),
            "function_declaration" => {
                let name = n.child_by_field_name("name").map_or("", |x| node_text(source, x));
                let head =
                    child_of_kind(n, "function_body").map_or("", |b| &source[n.start_byte()..b.start_byte()]);
                let is_async = head.split_whitespace().any(|w| w == "async");
                let class_level = is_static(n, source);
                // XCTest: class `setUp`, then per test `setUp() async`, `setUpWithError`, `setUp`, the test,
                // `tearDown`, `tearDownWithError`, `tearDown() async`, and class `tearDown` at the end.
                let phase = match (name, class_level, is_async) {
                    ("setUp", true, _) => Some(0),
                    ("setUp", false, true) => Some(1),
                    ("setUpWithError", false, _) => Some(2),
                    ("setUp", false, false) => Some(3),
                    ("tearDown", false, false) => Some(5),
                    ("tearDownWithError", false, _) => Some(6),
                    ("tearDown", false, true) => Some(7),
                    ("tearDown", true, _) => Some(8),
                    _ => None,
                };
                if let Some(k) = phase.filter(|_| xctest) {
                    (T_LIFECYCLE, k)
                } else if attributes(n, source).contains(&"Test")
                    || (xctest && !class_level && name.starts_with("test"))
                {
                    (T_TESTS, 0)
                } else if class_level {
                    (T_STATIC, 0)
                } else {
                    (T_HELPERS, 0)
                }
            }
            _ => return None,
        })
    }

    fn is_static(n: Node, source: &str) -> bool {
        child_of_kind(n, "modifiers").is_some_and(|m| {
            node_text(source, m)
                .split_whitespace()
                .any(|w| w == "static" || w == "class")
        })
    }

    fn member(n: Node, source: &str) -> Option<usize> {
        Some(match n.kind() {
            "class_declaration" | "protocol_declaration" | "typealias_declaration" => TYPES,
            "init_declaration" => INIT,
            "deinit_declaration" => FUNCTIONS,
            "subscript_declaration" => COMPUTED,
            "function_declaration" if is_static(n, source) => STATIC,
            "function_declaration" => {
                let head =
                    child_of_kind(n, "function_body").map_or("", |b| &source[n.start_byte()..b.start_byte()]);
                if head.contains("some View") {
                    VIEWS
                } else {
                    FUNCTIONS
                }
            }
            "property_declaration" => {
                if is_static(n, source) {
                    return Some(STATIC);
                }
                if has_child(n, &["computed_property"]) {
                    let name = child_of_kind(n, "pattern").map_or("", |p| node_text(source, p));
                    let ty = child_of_kind(n, "type_annotation").map_or("", |t| node_text(source, t));
                    return Some(if name == "body" {
                        BODY
                    } else if ty.contains("some View") {
                        VIEWS
                    } else {
                        COMPUTED
                    });
                }
                let wrappers: Vec<&str> = child_of_kind(n, "modifiers")
                    .map(|m| {
                        children(m)
                            .into_iter()
                            .filter(|a| a.kind() == "attribute")
                            .map(|a| {
                                node_text(source, a)
                                    .trim_start_matches('@')
                                    .split(|c: char| c == '(' || c.is_whitespace())
                                    .next()
                                    .unwrap_or("")
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if wrappers.iter().any(|w| ENVIRONMENT.contains(w)) {
                    ENV
                } else if wrappers.iter().any(|w| INPUT.contains(w)) {
                    INPUTS
                } else if wrappers.iter().any(|w| STATE.contains(w)) {
                    STATE_GROUP
                } else if wrappers.is_empty() && !has_child(n, &["="]) {
                    INPUTS
                } else {
                    STORED
                }
            }
            _ => return None,
        })
    }
}

mod kotlin {
    use super::*;

    const HEADER: &[&str] = &[
        "package_header",
        "import",
        "import_list",
        "file_annotation",
        "shebang_line",
    ];
    const MODIFIERS: &[&str] = &[
        "public",
        "private",
        "internal",
        "protected",
        "inline",
        "noinline",
        "crossinline",
        "suspend",
        "const",
        "data",
        "sealed",
        "enum",
        "abstract",
        "open",
        "final",
        "override",
        "lateinit",
        "tailrec",
        "operator",
        "infix",
        "external",
        "annotation",
        "value",
        "inner",
        "expect",
        "actual",
        "companion",
    ];

    // Groups, in order.
    const PROPERTIES: usize = 0;
    const TYPES: usize = 1;
    const COMPOSABLES: usize = 2;
    const PRIVATE_COMPOSABLES: usize = 3;
    const FUNCTIONS: usize = 4;
    const PREVIEWS: usize = 5;

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        if !source.contains("@Composable") {
            return vec![];
        }
        let nodes: Vec<Node> = named_children(root)
            .into_iter()
            .filter(|c| !is_comment(*c))
            .collect();
        let body_start = nodes
            .iter()
            .position(|n| !HEADER.contains(&n.kind()))
            .unwrap_or(nodes.len());
        let from = nodes[..body_start].last().map_or(0, |n| n.end_byte() as u32);
        let mut members = Vec::new();
        for n in &nodes[body_start..] {
            if HEADER.contains(&n.kind()) {
                return vec![];
            }
            let Some(rank) = declaration(node_text(source, *n)) else {
                return vec![];
            };
            members.push(Member::new(*n, rank, 0));
        }
        vec![Target {
            from,
            to: source.len() as u32,
            members,
            holder: 0,
            file_level: true,
        }]
    }

    /// A declaration read from its text: annotations and modifiers, then the keyword. (The grammar
    /// sometimes reads `@A @B private fun f()` as an expression; its span is right.)
    struct Head<'t> {
        annotations: Vec<&'t str>,
        modifiers: Vec<&'t str>,
        keyword: &'t str,
        /// Text after the keyword.
        rest: &'t str,
    }

    fn head(text: &str) -> Option<Head<'_>> {
        let mut rest = text;
        let mut annotations = Vec::new();
        let mut modifiers = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix('@') {
                let end = after
                    .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == ':'))
                    .unwrap_or(after.len());
                let name = &after[..end];
                annotations.push(name.rsplit(['.', ':']).next().unwrap_or(name));
                rest = &after[end..];
                if rest.starts_with('(') {
                    rest = &rest[balanced(rest)?..];
                }
                continue;
            }
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let word = &rest[..end];
            if MODIFIERS.contains(&word) {
                modifiers.push(word);
                rest = &rest[end..];
                continue;
            }
            return Some(Head {
                annotations,
                modifiers,
                keyword: word,
                rest: &rest[end..],
            });
        }
    }

    /// The group of a top-level declaration of a Compose file.
    pub(super) fn declaration(text: &str) -> Option<usize> {
        let h = head(text)?;
        let private = h.modifiers.iter().any(|m| *m == "private" || *m == "internal");
        match h.keyword {
            "val" | "var" => Some(PROPERTIES),
            "class" | "interface" | "object" | "typealias" => Some(TYPES),
            "fun" if h.rest.trim_start().starts_with("interface") => Some(TYPES),
            "fun" => Some(if h.annotations.iter().any(|a| a.contains("Preview")) {
                PREVIEWS
            } else if !h.annotations.contains(&"Composable") {
                FUNCTIONS
            } else if private {
                PRIVATE_COMPOSABLES
            } else {
                COMPOSABLES
            }),
            _ => None,
        }
    }

    // Class member groups, in order (Kotlin coding conventions, "class layout"). In a test class (JUnit
    // 4/5, kotlin.test, TestNG): lifecycle methods in the order they run, tests (in their order), helpers.
    const M_PROPERTIES: usize = 0;
    const M_CONSTRUCTORS: usize = 1;
    const M_LIFECYCLE: usize = 2;
    const M_TESTS: usize = 3;
    const M_METHODS: usize = 4;
    const M_COMPANION: usize = 5;
    const M_NESTED: usize = 6;

    /// Lifecycle annotations → when they run. (`kotlin.test.BeforeTest` runs before each test.)
    const PHASES: &[(&str, usize)] = &[
        ("BeforeSuite", 0),
        ("BeforeAll", 1),
        ("BeforeClass", 1),
        ("BeforeEach", 2),
        ("BeforeMethod", 2),
        ("Before", 2),
        ("BeforeTest", 2),
        ("AfterEach", 3),
        ("AfterMethod", 3),
        ("After", 3),
        ("AfterTest", 3),
        ("AfterAll", 4),
        ("AfterClass", 4),
        ("AfterSuite", 5),
    ];
    const TEST_ANNOTATIONS: &[&str] = &[
        "Test",
        "ParameterizedTest",
        "RepeatedTest",
        "TestFactory",
        "TestTemplate",
    ];

    /// The group of a class member, and its place in the group.
    pub(super) fn member(text: &str) -> Option<(usize, usize)> {
        let h = head(text)?;
        match h.keyword {
            // Property initialisers and `init` blocks run in order: one group keeps it.
            "val" | "var" | "init" => Some((M_PROPERTIES, 0)),
            "constructor" => Some((M_CONSTRUCTORS, 0)),
            "fun" if h.rest.trim_start().starts_with("interface") => Some((M_NESTED, 0)),
            "fun" => Some(
                if let Some((_, k)) = PHASES.iter().find(|(p, _)| h.annotations.contains(p)) {
                    (M_LIFECYCLE, *k)
                } else if h.annotations.iter().any(|a| TEST_ANNOTATIONS.contains(a)) {
                    (M_TESTS, 0)
                } else {
                    (M_METHODS, 0)
                },
            ),
            "object" if h.modifiers.contains(&"companion") => Some((M_COMPANION, 0)),
            "class" | "interface" | "object" | "typealias" => Some((M_NESTED, 0)),
            _ => None,
        }
    }

    /// Members of top-level classes and objects (not enum or annotation classes).
    pub(super) fn class_targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter(|c| matches!(c.kind(), "class_declaration" | "object_declaration"))
            .filter(|c| {
                head(node_text(source, *c))
                    .is_some_and(|h| !h.modifiers.iter().any(|m| *m == "enum" || *m == "annotation"))
            })
            .filter_map(|c| {
                let body = child_of_kind(c, "class_body")?;
                body_target(c, body, &|m| member(node_text(source, m)))
            })
            .collect()
    }

    /// Length of the parenthesised text `s` starts with, skipping string literals.
    fn balanced(s: &str) -> Option<usize> {
        let mut depth = 0usize;
        let mut chars = s.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                '"' => {
                    while let Some((_, c)) = chars.next() {
                        match c {
                            '\\' => {
                                chars.next();
                            }
                            '"' => break,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }
}

mod python {
    use super::*;

    /// Decorators that only wrap the function: moving the def changes nothing else.
    const DECORATORS: &[&str] = &[
        "property",
        "staticmethod",
        "classmethod",
        "cached_property",
        "functools.cached_property",
        "abstractmethod",
        "abc.abstractmethod",
        "override",
        "typing.override",
        "typing_extensions.override",
        "overload",
        "typing.overload",
    ];
    const CONSTRUCTORS: &[&str] = &["__new__", "__init__", "__post_init__"];
    /// unittest and pytest (xunit style) lifecycle methods, in the order they run.
    const PHASES: &[(&str, usize)] = &[
        ("setUpClass", 0),
        ("setup_class", 0),
        ("setUp", 1),
        ("setup_method", 1),
        ("setup", 1),
        ("asyncSetUp", 2),
        ("asyncTearDown", 3),
        ("tearDown", 4),
        ("teardown_method", 4),
        ("teardown", 4),
        ("tearDownClass", 5),
        ("teardown_class", 5),
    ];
    /// Module-level pytest (xunit style) lifecycle functions, in the order they run.
    const MODULE_PHASES: &[(&str, usize)] = &[
        ("setup_module", 0),
        ("setUpModule", 0),
        ("setup_function", 1),
        ("teardown_function", 2),
        ("teardown_module", 3),
        ("tearDownModule", 3),
    ];
    // Groups of a test class and of a pytest module, in order: shared values, fixtures, lifecycle in run
    // order, tests (in their order), helpers (in their order).
    const T_FIXTURES: usize = 3;
    const T_LIFECYCLE: usize = 4;
    const T_TESTS: usize = 5;
    const T_HELPERS: usize = 6;

    fn is_fixture(decorators: &[String]) -> bool {
        decorators
            .iter()
            .any(|d| d == "fixture" || d.ends_with(".fixture") || d.ends_with("_fixture"))
    }

    // Groups, in order.
    const DOCSTRING: usize = 0;
    const BODY: usize = 1;
    const INIT: usize = 2;
    const DUNDER: usize = 3;
    const PROPERTY: usize = 4;
    const CLASS_METHOD: usize = 5;
    const PUBLIC: usize = 6;
    const PRIVATE: usize = 7;

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter_map(|n| {
                let class = match n.kind() {
                    "class_definition" => n,
                    "decorated_definition" => child_of_kind(n, "class_definition")?,
                    _ => return None,
                };
                class_target(n, class, source)
            })
            .collect()
    }

    /// The parts of a def that Python evaluates when the def runs: decorators, default values,
    /// annotations.
    fn evaluated_at_def(n: Node, f: Node, source: &str) -> String {
        let mut t = String::new();
        for d in children(n).into_iter().filter(|c| c.kind() == "decorator") {
            t.push_str(node_text(source, d));
            t.push('\n');
        }
        if let Some(params) = f.child_by_field_name("parameters") {
            for p in named_children(params) {
                for field in ["value", "type"] {
                    if let Some(v) = p.child_by_field_name(field) {
                        t.push_str(node_text(source, v));
                        t.push('\n');
                    }
                }
            }
        }
        if let Some(r) = f.child_by_field_name("return_type") {
            t.push_str(node_text(source, r));
        }
        t
    }

    /// The class a top-level statement defines, through decorators.
    fn class_of(n: Node<'_>) -> Option<Node<'_>> {
        match n.kind() {
            "class_definition" => Some(n),
            "decorated_definition" => child_of_kind(n, "class_definition"),
            _ => None,
        }
    }

    /// `class TestCart:`, `class CartTests(unittest.TestCase):`, `class T(IsolatedAsyncioTestCase):`.
    fn is_test_class(class: Node, source: &str) -> bool {
        let name = child_of_kind(class, "identifier").map_or("", |n| node_text(source, n));
        let bases = child_of_kind(class, "argument_list").map_or("", |a| node_text(source, a));
        name.starts_with("Test") || bases.contains("TestCase")
    }

    /// A pytest module: its top-level functions and classes, when it holds tests. Statements (imports,
    /// constants, `pytestmark`, other classes) keep their order and come first; then fixtures, lifecycle
    /// functions, tests and test classes, helpers. Anything evaluated when the module loads (a statement,
    /// a decorator, a default value, a class body) that names a moving function leaves the file unchanged.
    pub(super) fn module_target(root: Node, source: &str) -> Vec<Target> {
        let nodes: Vec<Node> = named_children(root)
            .into_iter()
            .filter(|c| !is_comment(*c))
            .collect();
        let def_name = |n: Node| -> Option<String> {
            let (f, _) = def_of(n, source)?;
            Some(node_text(source, child_of_kind(f, "identifier")?).to_owned())
        };
        let test_class = |n: Node| class_of(n).is_some_and(|c| is_test_class(c, source));
        let names: Vec<String> = nodes.iter().filter_map(|n| def_name(*n)).collect();
        if !names.iter().any(|n| n.starts_with("test")) && !nodes.iter().any(|n| test_class(*n)) {
            return vec![];
        }
        let mut seen = std::collections::BTreeSet::new();
        if !names.iter().all(|n| seen.insert(n.as_str())) {
            return vec![];
        }
        let named = |t: &str| names.iter().any(|n| mentions(t, n));
        let mut members = Vec::with_capacity(nodes.len());
        // What each moving def or test class reads as the module loads, and what each statement assigns:
        // a statement that moves up must not reassign a name read above it.
        let mut reads: Vec<(usize, String)> = Vec::new();
        let mut assigns: Vec<(usize, Vec<String>)> = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            let (rank, sub) = if let Some((f, decorators)) = def_of(*n, source) {
                // Decorators, defaults and annotations run when the def runs (parameter names do not:
                // pytest fixtures are asked for by name).
                let evaluated = evaluated_at_def(*n, f, source);
                if named(&evaluated) {
                    return vec![];
                }
                reads.push((i, evaluated));
                let name = def_name(*n).unwrap_or_default();
                if is_fixture(&decorators) {
                    (T_FIXTURES, 0)
                } else if let Some((_, k)) = MODULE_PHASES.iter().find(|(p, _)| *p == name) {
                    (T_LIFECYCLE, *k)
                } else if name.starts_with("test") {
                    (T_TESTS, 0)
                } else {
                    (T_HELPERS, 0)
                }
            } else {
                // Statements and classes run as the module loads: before any moving def, so they must not
                // need one. A test class's own methods may (they run later).
                let runs_now = match class_of(*n) {
                    Some(c) => {
                        let body = child_of_kind(c, "block");
                        let mut t =
                            source[n.start_byte()..body.map_or(c.end_byte(), |b| b.start_byte())].to_owned();
                        for s in body.map(named_children).unwrap_or_default() {
                            if def_of(s, source).is_none() {
                                t.push('\n');
                                t.push_str(node_text(source, s));
                            }
                        }
                        t
                    }
                    // Imports bind names; they never read the module's own.
                    None if matches!(
                        n.kind(),
                        "import_statement" | "import_from_statement" | "future_import_statement"
                    ) =>
                    {
                        String::new()
                    }
                    None => node_text(source, *n).to_owned(),
                };
                if named(&runs_now) {
                    return vec![];
                }
                if test_class(*n) {
                    reads.push((i, runs_now));
                    (T_TESTS, 0)
                } else {
                    assigns.push((i, assigned_names(*n, source)));
                    (BODY, 0)
                }
            };
            let mut m = Member::new(*n, rank, sub);
            m.anchor = i;
            members.push(m);
        }
        for (i, read) in &reads {
            if assigns
                .iter()
                .any(|(j, names)| j > i && names.iter().any(|n| mentions(read, n)))
            {
                return vec![];
            }
        }
        vec![Target {
            from: 0,
            to: source.len() as u32,
            members,
            holder: 0,
            file_level: true,
        }]
    }

    /// Names a module-level statement binds: assignment targets, imports, a class.
    fn assigned_names(n: Node, source: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut collect = |t: Node| {
            let mut stack = vec![t];
            while let Some(x) = stack.pop() {
                if x.kind() == "identifier" {
                    out.push(node_text(source, x).to_owned());
                } else if !matches!(x.kind(), "attribute" | "subscript") {
                    stack.extend(named_children(x));
                }
            }
        };
        match n.kind() {
            "expression_statement" => {
                for a in named_children(n) {
                    if matches!(a.kind(), "assignment" | "augmented_assignment")
                        && let Some(left) = a.child_by_field_name("left")
                    {
                        collect(left);
                    }
                }
            }
            "import_statement" | "import_from_statement" => {
                for c in named_children(n) {
                    match c.kind() {
                        "aliased_import" => {
                            if let Some(alias) = c.child_by_field_name("alias") {
                                collect(alias);
                            }
                        }
                        "dotted_name" if c.prev_sibling().is_some_and(|p| p.kind() != "from") => {
                            if let Some(first) = named_children(c).first() {
                                collect(*first);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                if let Some(c) = class_of(n).and_then(|c| child_of_kind(c, "identifier")) {
                    collect(c);
                }
            }
        }
        out
    }

    /// The function a member defines, with its decorators' names.
    fn def_of<'t>(n: Node<'t>, source: &str) -> Option<(Node<'t>, Vec<String>)> {
        match n.kind() {
            "function_definition" => Some((n, vec![])),
            "decorated_definition" => {
                let f = child_of_kind(n, "function_definition")?;
                let names = children(n)
                    .into_iter()
                    .filter(|c| c.kind() == "decorator")
                    .map(|d| {
                        let t = node_text(source, d).trim_start_matches('@').trim();
                        t.split('(').next().unwrap_or(t).trim().to_owned()
                    })
                    .collect();
                Some((f, names))
            }
            _ => None,
        }
    }

    fn class_target(holder: Node, class: Node, source: &str) -> Option<Target> {
        let body = child_of_kind(class, "block")?;
        let nodes: Vec<Node> = named_children(body)
            .into_iter()
            .filter(|c| !is_comment(*c))
            .collect();
        let defs: Vec<Option<(String, Vec<String>)>> = nodes
            .iter()
            .map(|n| {
                def_of(*n, source).and_then(|(f, d)| {
                    Some((node_text(source, child_of_kind(f, "identifier")?).to_owned(), d))
                })
            })
            .collect();
        let names: Vec<&str> = defs.iter().flatten().map(|(n, _)| n.as_str()).collect();
        let test = is_test_class(class, source);
        let mut members: Vec<Member> = Vec::with_capacity(nodes.len());
        for (i, n) in nodes.iter().enumerate() {
            let Some((name, decorators)) = &defs[i] else {
                // Runs when the class body runs: keeps its order, and must not need a method.
                if names.iter().any(|d| mentions(node_text(source, *n), d)) {
                    return None;
                }
                let docstring = i == 0
                    && n.kind() == "expression_statement"
                    && named_children(*n).iter().all(|c| c.kind() == "string");
                members.push(Member::new(*n, if docstring { DOCSTRING } else { BODY }, 0));
                continue;
            };
            let known = |d: &String| {
                DECORATORS.contains(&d.as_str())
                    || [".setter", ".getter", ".deleter"]
                        .iter()
                        .any(|s| d.strip_suffix(s) == Some(name.as_str()))
            };
            // Test methods carry markers (`@pytest.mark.…`, `@patch(…)`, `@unittest.skip…`): wrappers
            // too, and a test class's methods keep their order inside each group.
            if !test && !decorators.iter().all(known) {
                return None;
            }
            // A def named like an earlier one (overloads, property setters) stays right after it.
            if let Some(first) = (0..i).find(|&j| defs[j].as_ref().is_some_and(|(n, _)| n == name)) {
                let (rank, sub) = (members[first].rank, members[first].sub);
                let mut m = Member::new(*n, rank, sub);
                m.anchor = members[first].anchor;
                members.push(m);
                continue;
            }
            let has = |d: &str| decorators.iter().any(|x| x == d || x.ends_with(&format!(".{d}")));
            let (rank, sub) = if let Some(k) = CONSTRUCTORS.iter().position(|c| c == name) {
                (INIT, k)
            } else if test && is_fixture(decorators) {
                (T_FIXTURES, 0)
            } else if let Some((_, k)) = PHASES.iter().find(|(p, _)| test && p == name) {
                (T_LIFECYCLE, *k)
            } else if test && name.starts_with("test") {
                (T_TESTS, 0)
            } else if test {
                (T_HELPERS, 0)
            } else if name.starts_with("__") && name.ends_with("__") {
                (DUNDER, 0)
            } else if has("property") || has("cached_property") {
                (PROPERTY, 0)
            } else if has("classmethod") || has("staticmethod") {
                (CLASS_METHOD, 0)
            } else if name.starts_with('_') {
                (PRIVATE, 0)
            } else {
                (PUBLIC, 0)
            };
            let mut m = Member::new(*n, rank, sub);
            m.anchor = i;
            members.push(m);
        }
        // Without an anchor of their own, statements keep their order by index.
        for (i, m) in members.iter_mut().enumerate() {
            if m.rank <= BODY {
                m.anchor = i;
            }
        }
        Some(Target {
            from: body.start_byte() as u32,
            to: body.end_byte() as u32,
            members,
            holder: holder.start_byte() as u32,
            file_level: false,
        })
    }
}

mod java {
    use super::*;

    // Groups, in order. In a test class (JUnit 3/4/5, TestNG): lifecycle methods in the order they run,
    // then the tests (in their order: some runners depend on it), then helpers.
    const STATIC_FIELDS: usize = 0;
    const FIELDS: usize = 1;
    const CONSTRUCTORS: usize = 2;
    const LIFECYCLE: usize = 3;
    const TESTS: usize = 4;
    const METHODS: usize = 5;
    const TYPES: usize = 6;

    /// Lifecycle annotations → when they run (JUnit 4/5, TestNG).
    const PHASES: &[(&str, usize)] = &[
        ("BeforeSuite", 0),
        ("BeforeTest", 1),
        ("BeforeAll", 2),
        ("BeforeClass", 2),
        ("BeforeGroups", 3),
        ("BeforeEach", 4),
        ("BeforeMethod", 4),
        ("Before", 4),
        ("AfterEach", 5),
        ("AfterMethod", 5),
        ("After", 5),
        ("AfterGroups", 6),
        ("AfterAll", 7),
        ("AfterClass", 7),
        ("AfterTest", 8),
        ("AfterSuite", 9),
    ];
    const TEST_ANNOTATIONS: &[&str] = &[
        "Test",
        "ParameterizedTest",
        "RepeatedTest",
        "TestFactory",
        "TestTemplate",
        "Property",
        "Example",
    ];

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        named_children(root)
            .into_iter()
            .filter(|c| c.kind() == "class_declaration")
            .filter_map(|c| {
                // JUnit 3: `extends TestCase`, lifecycle and tests by name.
                let junit3 = c
                    .child_by_field_name("superclass")
                    .is_some_and(|s| node_text(source, s).trim_end().ends_with("TestCase"));
                body_target(c, child_of_kind(c, "class_body")?, &|m| member(m, source, junit3))
            })
            .collect()
    }

    fn is_static(n: Node) -> bool {
        child_of_kind(n, "modifiers").is_some_and(|m| has_child(m, &["static"]))
    }

    /// Simple names of a declaration's annotations (`@org.junit.Test` → `Test`).
    fn annotations<'s>(n: Node, source: &'s str) -> Vec<&'s str> {
        let Some(mods) = child_of_kind(n, "modifiers") else {
            return vec![];
        };
        named_children(mods)
            .into_iter()
            .filter(|a| matches!(a.kind(), "marker_annotation" | "annotation"))
            .filter_map(|a| a.child_by_field_name("name"))
            .map(|name| node_text(source, name).rsplit('.').next().unwrap_or(""))
            .collect()
    }

    fn method(n: Node, source: &str, junit3: bool) -> (usize, usize) {
        let names = annotations(n, source);
        if let Some(phase) = names
            .iter()
            .find_map(|a| PHASES.iter().find(|(p, _)| p == a).map(|(_, w)| *w))
        {
            return (LIFECYCLE, phase);
        }
        if names.iter().any(|a| TEST_ANNOTATIONS.contains(a)) {
            return (TESTS, 0);
        }
        if junit3 {
            let name = n.child_by_field_name("name").map_or("", |x| node_text(source, x));
            match name {
                "setUp" => return (LIFECYCLE, 4),
                "tearDown" => return (LIFECYCLE, 5),
                _ if name.starts_with("test") => return (TESTS, 0),
                _ => {}
            }
        }
        (METHODS, 0)
    }

    fn member(n: Node, source: &str, junit3: bool) -> Option<(usize, usize)> {
        Some(match n.kind() {
            // Initialisers run in order: static ones at class load, instance ones per object.
            "field_declaration" if is_static(n) => (STATIC_FIELDS, 0),
            "static_initializer" => (STATIC_FIELDS, 0),
            "field_declaration" | "block" => (FIELDS, 0),
            "constructor_declaration" | "compact_constructor_declaration" => (CONSTRUCTORS, 0),
            "method_declaration" => method(n, source, junit3),
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration" => (TYPES, 0),
            _ => return None,
        })
    }
}

mod go {
    use super::*;

    const HEADER: &[&str] = &["package_clause", "import_declaration"];

    // Groups, in order. In a test file: `TestMain`, then tests, benchmarks, fuzz tests and examples (in
    // their order), then helpers.
    const CONSTANTS: usize = 0;
    const VARIABLES: usize = 1;
    const INITS: usize = 2;
    const TYPES: usize = 3;
    const TEST_MAIN: usize = 4;
    const TESTS: usize = 5;
    const FUNCTIONS: usize = 6;

    /// testify suite lifecycle methods, in the order they run.
    const SUITE_PHASES: &[&str] = &[
        "SetupSuite",
        "SetupTest",
        "BeforeTest",
        "AfterTest",
        "TearDownTest",
        "TearDownSuite",
    ];

    /// `TestX`, `Test_x`, `BenchmarkX`, `FuzzX`, `Example`, `ExampleX_y`: what `go test` runs.
    pub(super) fn is_test_name(name: &str) -> bool {
        if name.starts_with("Example") {
            return true;
        }
        ["Test", "Benchmark", "Fuzz"].iter().any(|p| {
            name.strip_prefix(p)
                .is_some_and(|r| r.is_empty() || !r.starts_with(|c: char| c.is_lowercase()))
        })
    }

    /// `(s *Stack[T])` → `Stack`.
    fn receiver_type(receiver: &str) -> &str {
        let inner = receiver
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim();
        let ty = inner.rsplit(char::is_whitespace).next().unwrap_or(inner);
        let ty = ty.trim_start_matches('*');
        ty.split('[').next().unwrap_or(ty)
    }

    pub(super) fn targets(root: Node, source: &str) -> Vec<Target> {
        let nodes: Vec<Node> = named_children(root)
            .into_iter()
            .filter(|c| !is_comment(*c))
            .collect();
        let body_start = nodes
            .iter()
            .position(|n| !HEADER.contains(&n.kind()))
            .unwrap_or(nodes.len());
        let from = nodes[..body_start].last().map_or(0, |n| n.end_byte() as u32);
        let body = &nodes[body_start..];
        // Types declared here, by name → index in `body`.
        let mut types: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, n) in body.iter().enumerate() {
            if n.kind() == "type_declaration" {
                for spec in named_children(*n) {
                    if let Some(name) = child_of_kind(spec, "type_identifier") {
                        types.entry(node_text(source, name)).or_insert(i);
                    }
                }
            }
        }
        let tests = source.contains("\"testing\"");
        let mut members = Vec::with_capacity(body.len());
        for (i, n) in body.iter().enumerate() {
            let (rank, sub, anchor) = match n.kind() {
                "const_declaration" => (CONSTANTS, 0, i),
                "var_declaration" => (VARIABLES, 0, i),
                "type_declaration" => (TYPES, 0, i),
                "function_declaration" => {
                    let name = child_of_kind(*n, "identifier").map_or("", |id| node_text(source, id));
                    let constructs = name
                        .strip_prefix("New")
                        .or_else(|| name.strip_prefix("new"))
                        .and_then(|t| types.get(t));
                    match constructs {
                        _ if name == "init" => (INITS, 0, i),
                        _ if tests && name == "TestMain" => (TEST_MAIN, 0, i),
                        _ if tests && is_test_name(name) => (TESTS, 0, i),
                        Some(&t) => (TYPES, 1, t),
                        None => (FUNCTIONS, 0, i),
                    }
                }
                "method_declaration" => {
                    let receiver = child_of_kind(*n, "parameter_list").map_or("", |p| node_text(source, p));
                    let name = child_of_kind(*n, "field_identifier").map_or("", |id| node_text(source, id));
                    // A test suite's methods: lifecycle in run order, tests, helpers (each in their order).
                    let slot = if !tests {
                        2
                    } else if let Some(k) = SUITE_PHASES.iter().position(|p| *p == name) {
                        2 + k
                    } else if name.starts_with("Test") {
                        2 + SUITE_PHASES.len()
                    } else {
                        3 + SUITE_PHASES.len()
                    };
                    match types.get(receiver_type(receiver)) {
                        Some(&t) => (TYPES, slot, t),
                        None => (FUNCTIONS, 0, i),
                    }
                }
                _ => return vec![],
            };
            // Sort key is (rank, sub, anchor): a type's constructors and methods follow it, so the type's
            // own position must come first.
            let mut m = Member::new(*n, rank, 0);
            m.anchor = anchor * 16 + sub;
            members.push(m);
        }
        vec![Target {
            from,
            to: source.len() as u32,
            members,
            holder: 0,
            file_level: true,
        }]
    }

    #[cfg(test)]
    #[test]
    fn receivers() {
        assert_eq!(receiver_type("(s *Server)"), "Server");
        assert_eq!(receiver_type("(s *Stack[T])"), "Stack");
        assert_eq!(receiver_type("(Server)"), "Server");
    }
}

#[cfg(test)]
mod tests {
    use super::kotlin::declaration;

    #[test]
    fn kotlin_declarations() {
        assert_eq!(declaration("@Composable\nfun A() {}"), Some(2));
        assert_eq!(declaration("@Composable private fun A() {}"), Some(3));
        assert_eq!(
            declaration("@Preview(name = \"a (b\")\n@Composable\nprivate fun P() {}"),
            Some(5)
        );
        assert_eq!(declaration("private const val X = 1"), Some(0));
        assert_eq!(declaration("data class S(val a: Int)"), Some(1));
        assert_eq!(declaration("fun interface F { fun f() }"), Some(1));
        assert_eq!(declaration("fun Modifier.pad() = this"), Some(4));
        assert_eq!(declaration("Foo()"), None);
    }

    #[test]
    fn kotlin_members() {
        use super::kotlin::member;
        assert_eq!(member("private val x = 1"), Some((0, 0)));
        assert_eq!(member("init { load() }"), Some((0, 0)));
        assert_eq!(member("constructor(a: Int) : this()"), Some((1, 0)));
        assert_eq!(member("@BeforeEach fun setUp() {}"), Some((2, 2)));
        assert_eq!(member("@org.junit.Test fun adds() {}"), Some((3, 0)));
        assert_eq!(member("@Override\noverride fun f() {}"), Some((4, 0)));
        assert_eq!(member("companion object { const val A = 1 }"), Some((5, 0)));
        assert_eq!(member("data class Inner(val a: Int)"), Some((6, 0)));
    }

    #[test]
    fn words() {
        assert!(super::mentions("x = property(_get)", "_get"));
        assert!(!super::mentions("x = _get_y", "_get"));
    }
}
