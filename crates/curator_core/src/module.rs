//! Top-level layout of a file (DESIGN §5.1 "Around the component" and "Other file kinds").
//!
//! Every top-level statement gets a role (type, constant, helper, component, statics, styles,
//! export, mock, test, …). Each file kind orders roles its own way. Sorting reuses the safety model
//! of component bodies (§7): statements move only inside segments between barriers (imports,
//! re-exports, `let` / `var`, unknown side-effect statements, `// curator-ignore`), never above
//! something they use while the module loads, and module-level side effects keep their order.
//!
//! A component's `Props` type sits directly above it; its statics (`X.displayName = …`) and
//! wrappers (`const Y = memo(X)`) directly below it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;

use crate::analyze::{Collector, callee_path};
use crate::layout::{Chunk, HoistReason, Node, build_chunks, leading_comments, rebuild, text};
use crate::options::{OnUnsafeMove, Options, Placement as Place};
use crate::report::{Finding, Severity};

/// How a file is laid out (§6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    /// Components, hooks, utils, reducers, context, selectors, stores.
    Generic,
    /// Redux Toolkit slice or RTK Query API.
    Slice,
    Saga,
    Test,
    Story,
    /// Next.js / Remix / Expo Router route files.
    Route,
    /// Only types, interfaces and enums.
    Types,
    /// App entry files and codegen specs: imports grouped only.
    Fixed,
    /// The `<script setup>` block of a Vue single-file component.
    #[serde(rename = "vue-setup")]
    VueSetup,
    /// The `<script>` block of a Svelte component (runes or Svelte 4).
    Svelte,
}

impl FileKind {
    pub fn name(self) -> &'static str {
        match self {
            FileKind::Generic => "generic",
            FileKind::Slice => "slice",
            FileKind::Saga => "saga",
            FileKind::Test => "test",
            FileKind::Story => "story",
            FileKind::Route => "route",
            FileKind::Types => "types",
            FileKind::Fixed => "fixed",
            FileKind::VueSetup => "vue-setup",
            FileKind::Svelte => "svelte",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Mock,
    Enum,
    TypeAlias,
    Interface,
    Constant,
    Styles,
    Helper,
    Exported,
    Worker,
    Watcher,
    RouteConfig,
    Metadata,
    StaticParams,
    Loader,
    Action,
    /// Component, hook, class component, reducer, slice, API, store.
    Main,
    /// A `Props` type attached above its component.
    PropsType,
    /// `X.displayName = …` attached below its component.
    Statics,
    /// `const Y = memo(X)` attached below its component.
    Wrappers,
    ErrorBoundary,
    MapProps,
    DataFns,
    SliceOutputs,
    StoryMeta,
    DefaultExport,
    Story,
    /// `beforeAll`, `before`, `test.beforeAll`, `suiteSetup`.
    HooksBeforeAll,
    /// `beforeEach`, `test.beforeEach`, `setup`.
    HooksBefore,
    /// `afterEach`, `test.afterEach`, `teardown`.
    HooksAfter,
    /// `afterAll`, `after`, `test.afterAll`, `suiteTeardown`.
    HooksAfterAll,
    Tests,
    /// `defineProps`, `defineEmits`, `defineModel`, `$props()`.
    Macro,
    /// `useRoute()`, `storeToRefs(store)`, `inject(…)`, `getContext(…)`.
    Composable,
    /// `ref`, `reactive`, `$state`.
    State,
    /// `computed`, `$derived`.
    Computed,
    /// `watch`, `watchEffect`, `$effect`.
    Watch,
    /// `onMounted`, `onUnmounted`, `onMount`, `onDestroy`.
    Lifecycle,
    /// `defineExpose`.
    Expose,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Mock => "mocks",
            Role::Enum => "enums",
            Role::TypeAlias | Role::Interface => "types",
            Role::Constant => "constants",
            Role::Styles => "styles",
            Role::Helper => "helpers",
            Role::Exported => "exported functions",
            Role::Worker => "worker sagas",
            Role::Watcher => "watcher sagas",
            Role::RouteConfig => "route config",
            Role::Metadata => "metadata",
            Role::StaticParams => "static params",
            Role::Loader => "loader",
            Role::Action => "action",
            Role::Main | Role::PropsType | Role::Statics | Role::Wrappers => "main",
            Role::ErrorBoundary => "error boundary",
            Role::MapProps => "mapStateToProps",
            Role::DataFns => "data functions",
            Role::SliceOutputs => "slice outputs",
            Role::StoryMeta => "story meta",
            Role::DefaultExport => "exports",
            Role::Story => "stories",
            Role::HooksBeforeAll => "before-all hooks",
            Role::HooksBefore => "before-each hooks",
            Role::HooksAfter => "after-each hooks",
            Role::HooksAfterAll => "after-all hooks",
            Role::Tests => "tests",
            Role::Macro => "props and emits",
            Role::Composable => "composables",
            Role::State => "state",
            Role::Computed => "computed",
            Role::Watch => "watchers",
            Role::Lifecycle => "lifecycle",
            Role::Expose => "expose",
        }
    }
}

/// Role groups in output order for a kind; roles in one group share a rank.
fn order_for(kind: FileKind, options: &Options) -> Vec<Vec<Role>> {
    use Role::*;
    let styles_before = options.module.styles == Place::Before;
    let helpers_after = options.module.helpers == Place::After;
    let types = vec![Enum, TypeAlias, Interface];
    let main = vec![Main, PropsType, Statics, Wrappers];
    let mut order: Vec<Vec<Role>> = match kind {
        FileKind::Types => vec![vec![Enum], vec![TypeAlias], vec![Interface], vec![DefaultExport]],
        FileKind::Slice => vec![
            types,
            vec![Constant],
            vec![Styles],
            vec![Helper],
            main,
            vec![SliceOutputs],
            vec![Exported],
            vec![MapProps],
            vec![DefaultExport],
        ],
        FileKind::Saga => vec![
            types,
            vec![Constant],
            vec![Worker],
            vec![Helper],
            vec![Exported],
            vec![Watcher],
            main,
            vec![DefaultExport],
        ],
        FileKind::Test => vec![
            vec![Mock],
            types,
            vec![Constant, Styles],
            vec![HooksBeforeAll],
            vec![HooksBefore],
            vec![HooksAfter],
            vec![HooksAfterAll],
            vec![Tests],
            vec![Helper, Exported, Main, PropsType, Statics, Wrappers],
            vec![DefaultExport],
        ],
        FileKind::Story => vec![
            types,
            vec![Constant],
            vec![Styles],
            vec![Helper],
            vec![Exported],
            main,
            vec![StoryMeta],
            vec![DefaultExport],
            vec![Story],
        ],
        // Script blocks: the React order (props → store → state → derived → effects → handlers), in Vue /
        // Svelte terms.
        FileKind::VueSetup | FileKind::Svelte => vec![
            types,
            vec![Macro],
            vec![Constant],
            vec![Composable],
            vec![State],
            vec![Computed],
            vec![Watch],
            vec![Lifecycle],
            vec![Helper, Exported, Main],
            vec![Expose],
            vec![DefaultExport],
        ],
        FileKind::Route | FileKind::Generic | FileKind::Fixed => vec![
            types,
            vec![Constant],
            vec![Styles],
            vec![Helper],
            vec![Exported],
            vec![Worker],
            vec![Watcher],
            vec![RouteConfig],
            vec![Metadata],
            vec![StaticParams],
            vec![Loader],
            vec![Action],
            main,
            vec![ErrorBoundary],
            vec![MapProps],
            vec![DataFns],
            vec![SliceOutputs],
            vec![DefaultExport],
        ],
    };
    let take = |order: &mut Vec<Vec<Role>>, role: Role| {
        for g in order.iter_mut() {
            g.retain(|r| *r != role);
        }
        order.retain(|g| !g.is_empty());
    };
    if !matches!(
        kind,
        FileKind::Test | FileKind::Types | FileKind::VueSetup | FileKind::Svelte
    ) {
        let main_at = order.iter().position(|g| g.contains(&Main)).unwrap_or(0);
        if !styles_before && order.iter().any(|g| g == &vec![Styles]) {
            take(&mut order, Styles);
            // Below the components and their statics, above the exports.
            let at = order
                .iter()
                .position(|g| g.contains(&DefaultExport))
                .unwrap_or(order.len());
            let at = order
                .iter()
                .position(|g| g.contains(&SliceOutputs))
                .map_or(at, |p| p.min(at));
            order.insert(at.max(main_at + 1), vec![Styles]);
        }
        if helpers_after && order.iter().any(|g| g == &vec![Helper]) {
            take(&mut order, Helper);
            let main_at = order.iter().position(|g| g.contains(&Main)).unwrap_or(0);
            order.insert(main_at + 1, vec![Helper]);
        }
    }
    order
}

fn rank_of(order: &[Vec<Role>], role: Role) -> usize {
    order.iter().position(|g| g.contains(&role)).unwrap_or_else(|| {
        order
            .iter()
            .position(|g| g.contains(&Role::Constant))
            .unwrap_or(0)
    })
}

// ---------------------------------------------------------------------------------------------
// Kind detection (§6.3)

const NEXT_ROUTE_FILES: &[&str] = &[
    "page",
    "layout",
    "route",
    "template",
    "loading",
    "error",
    "not-found",
    "default",
    "global-error",
];

pub fn detect_kind(path: &Path, source: &str, program: &Program) -> FileKind {
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = file.split('.').next().unwrap_or("");
    let in_dir = |d: &str| path.components().any(|c| c.as_os_str() == d);
    if source.contains("AppRegistry.registerComponent")
        || source.contains("TurboModuleRegistry")
        || source.contains("codegenNativeComponent")
        || source.contains("AppRegistry.registerHeadlessTask")
    {
        return FileKind::Fixed;
    }
    if file.contains(".test.") || file.contains(".spec.") || in_dir("__tests__") {
        return FileKind::Test;
    }
    if file.contains(".stories.") {
        return FileKind::Story;
    }
    let exports = |names: &[&str]| {
        names.iter().any(|n| {
            source.contains(&format!("export async function {n}"))
                || source.contains(&format!("export function {n}"))
                || source.contains(&format!("export const {n}"))
        })
    };
    if (in_dir("app") && (NEXT_ROUTE_FILES.contains(&stem) || stem == "_layout" || stem.starts_with('+')))
        || (in_dir("routes") && exports(&["loader", "action", "meta", "clientLoader"]))
        || (in_dir("pages") && exports(&["getStaticProps", "getServerSideProps", "getStaticPaths"]))
    {
        return FileKind::Route;
    }
    if source.contains("createSlice(") || source.contains("createApi(") {
        return FileKind::Slice;
    }
    if source.contains("function*")
        && (source.contains("redux-saga") || source.contains("takeLatest") || source.contains("takeEvery"))
    {
        return FileKind::Saga;
    }
    let only_types = !program.body.is_empty()
        && program.body.iter().all(|s| match s {
            Statement::TSTypeAliasDeclaration(_)
            | Statement::TSInterfaceDeclaration(_)
            | Statement::TSEnumDeclaration(_)
            | Statement::ImportDeclaration(_) => true,
            Statement::ExportNamedDeclaration(_) => true,
            Statement::ExportDeclaration(e) => matches!(
                e.declaration,
                Declaration::TSTypeAliasDeclaration(_)
                    | Declaration::TSInterfaceDeclaration(_)
                    | Declaration::TSEnumDeclaration(_)
            ),
            _ => false,
        })
        && program
            .body
            .iter()
            .any(|s| !matches!(s, Statement::ImportDeclaration(_)));
    if only_types {
        return FileKind::Types;
    }
    FileKind::Generic
}

// ---------------------------------------------------------------------------------------------
// Classification

/// Chains: statements sharing a bit keep their relative order.
const CHAIN_IMPURE: u32 = 1;
const CHAIN_MOCK: u32 = 1 << 1;
/// Each hook kind keeps its own order; a `beforeAll` may move above a `beforeEach` (the runner runs
/// all `beforeAll` first whatever their place).
const CHAIN_BEFORE: u32 = 1 << 2;
const CHAIN_AFTER: u32 = 1 << 3;
const CHAIN_BEFORE_ALL: u32 = 1 << 8;
const CHAIN_AFTER_ALL: u32 = 1 << 9;
const CHAIN_TESTS: u32 = 1 << 4;
/// Composables, watchers and lifecycle hooks each keep their relative order (registration order).
const CHAIN_COMPOSABLE: u32 = 1 << 5;
const CHAIN_WATCH: u32 = 1 << 6;
const CHAIN_LIFECYCLE: u32 = 1 << 7;

/// Callee of a call, through `withDefaults(…)`-free member access: `$state.raw` → `$state`.
fn call_name(e: &Expression) -> Option<String> {
    let Expression::CallExpression(call) = e.get_inner_expression() else {
        return None;
    };
    match call.callee.get_inner_expression() {
        Expression::Identifier(i) => Some(i.name.to_string()),
        Expression::StaticMemberExpression(m) => match &m.object {
            Expression::Identifier(o) if o.name.starts_with('$') => Some(o.name.to_string()),
            _ => None,
        },
        _ => None,
    }
}

const VUE_LIFECYCLE: &[&str] = &[
    "onBeforeMount",
    "onMounted",
    "onBeforeUpdate",
    "onUpdated",
    "onBeforeUnmount",
    "onUnmounted",
    "onActivated",
    "onDeactivated",
    "onErrorCaptured",
    "onServerPrefetch",
    "onRenderTracked",
    "onRenderTriggered",
];
const SVELTE_LIFECYCLE: &[&str] = &["onMount", "onDestroy", "beforeUpdate", "afterUpdate", "tick"];

/// Role of a script-block statement by the framework call it makes, with its chain bits.
fn framework_role(kind: FileKind, name: &str) -> Option<(Role, u32)> {
    let use_hook = name
        .strip_prefix("use")
        .and_then(|r| r.chars().next())
        .is_some_and(|c| c.is_ascii_uppercase());
    match kind {
        FileKind::VueSetup => Some(match name {
            "defineProps" | "defineEmits" | "defineModel" | "defineSlots" | "defineOptions"
            | "withDefaults" => (Role::Macro, 0),
            "ref" | "reactive" | "shallowRef" | "shallowReactive" | "toRef" | "toRefs" | "customRef"
            | "readonly" | "useTemplateRef" => (Role::State, 0),
            "computed" => (Role::Computed, 0),
            "watch" | "watchEffect" | "watchPostEffect" | "watchSyncEffect" => (Role::Watch, CHAIN_WATCH),
            "defineExpose" => (Role::Expose, 0),
            "storeToRefs" | "inject" => (Role::Composable, CHAIN_COMPOSABLE),
            _ if VUE_LIFECYCLE.contains(&name) => (Role::Lifecycle, CHAIN_LIFECYCLE),
            _ if use_hook => (Role::Composable, CHAIN_COMPOSABLE),
            _ => return None,
        }),
        FileKind::Svelte => Some(match name {
            "$props" => (Role::Macro, 0),
            "$state" => (Role::State, 0),
            "$derived" => (Role::Computed, 0),
            "$effect" => (Role::Watch, CHAIN_WATCH),
            "getContext" => (Role::Composable, CHAIN_COMPOSABLE),
            _ if SVELTE_LIFECYCLE.contains(&name) => (Role::Lifecycle, CHAIN_LIFECYCLE),
            _ if use_hook => (Role::Composable, CHAIN_COMPOSABLE),
            _ => return None,
        }),
        _ => None,
    }
}

const TEST_CALLBACK_LAZY: &[&str] = &[
    "memo",
    "React.memo",
    "forwardRef",
    "React.forwardRef",
    "lazy",
    "React.lazy",
    "observer",
    "createSelector",
    "createAsyncThunk",
    "createAction",
    "it",
    "test",
    "fit",
    "xit",
    "it.only",
    "it.skip",
    "it.todo",
    "it.failing",
    "it.concurrent",
    "test.only",
    "test.skip",
    "test.todo",
    "test.failing",
    "test.concurrent",
    "beforeEach",
    "afterEach",
    "beforeAll",
    "afterAll",
    "before",
    "after",
    "setup",
    "teardown",
    "suiteSetup",
    "suiteTeardown",
    "specify",
    "xspecify",
    "bench",
    "test.fixme",
    "test.fail",
    "test.slow",
    "test.beforeEach",
    "test.afterEach",
    "test.beforeAll",
    "test.afterAll",
];

struct Info {
    role: Option<Role>,
    label: String,
    declared: BTreeSet<SymbolId>,
    eager: BTreeSet<SymbolId>,
    lazy: BTreeSet<SymbolId>,
    hoisted_function: bool,
    function_like: bool,
    chains: u32,
    /// Symbol whose member this statement assigns (`X.displayName = …`), or which it wraps
    /// (`memo(X)`), for attaching.
    target: Option<SymbolId>,
}

impl Info {
    fn barrier(label: impl Into<String>) -> Self {
        Info {
            role: None,
            label: label.into(),
            declared: BTreeSet::new(),
            eager: BTreeSet::new(),
            lazy: BTreeSet::new(),
            hoisted_function: false,
            function_like: false,
            chains: 0,
            target: None,
        }
    }
}

struct Ctx<'s> {
    source: &'s str,
    scoping: &'s Scoping,
    options: &'s Options,
    kind: FileKind,
    /// Top-level statements that hold a component or hook (from the organiser's targets).
    main_spans: &'s BTreeSet<u32>,
}

fn label(source: &str, span: Span) -> String {
    let one: String = text(source, span)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if one.chars().count() > 40 {
        format!("{}…", one.chars().take(39).collect::<String>())
    } else {
        one
    }
}

fn is_function_expr(e: &Expression) -> bool {
    matches!(
        e.get_inner_expression(),
        Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
    )
}

fn is_reducer_name(n: &str) -> bool {
    n.ends_with("Reducer") || n.ends_with("reducer")
}

fn is_map_props(n: &str) -> bool {
    n.starts_with("map") && n.ends_with("ToProps")
}

fn route_role(kind: FileKind, name: &str) -> Option<Role> {
    if kind != FileKind::Route {
        return None;
    }
    Some(match name {
        "dynamic" | "dynamicParams" | "revalidate" | "fetchCache" | "runtime" | "preferredRegion"
        | "maxDuration" | "experimental_ppr" | "unstable_settings" => Role::RouteConfig,
        "metadata" | "generateMetadata" | "viewport" | "generateViewport" | "meta" | "links" | "headers" => {
            Role::Metadata
        }
        "generateStaticParams" => Role::StaticParams,
        "loader" | "clientLoader" => Role::Loader,
        "action" | "clientAction" => Role::Action,
        "ErrorBoundary" | "HydrateFallback" => Role::ErrorBoundary,
        "getStaticProps" | "getServerSideProps" | "getStaticPaths" => Role::DataFns,
        _ => return None,
    })
}

/// Generator that starts other sagas (`takeLatest`, `all`, `fork`, …).
fn is_watcher(source: &str, span: Span) -> bool {
    let t = text(source, span);
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    [
        "takeLatest(",
        "takeEvery(",
        "takeLeading(",
        "all(",
        "fork(",
        "spawn(",
        "throttle(",
        "debounce(",
    ]
    .iter()
    .any(|p| {
        t.match_indices(p)
            .any(|(i, _)| !t[..i].chars().next_back().is_some_and(is_word))
    })
}

fn classify(stmt: &Statement, ctx: &Ctx) -> Info {
    let s = ctx.source;
    match stmt {
        Statement::FunctionDeclaration(f) => function_decl(f, false, stmt.span(), ctx),
        Statement::ClassDeclaration(c) => class_decl(c, false, stmt.span(), ctx),
        Statement::VariableDeclaration(v) => variable(v, false, stmt.span(), ctx),
        Statement::TSTypeAliasDeclaration(t) => type_decl(&t.id, Role::TypeAlias),
        Statement::TSInterfaceDeclaration(t) => type_decl(&t.id, Role::Interface),
        Statement::TSEnumDeclaration(e) => enum_decl(e, ctx),
        Statement::TSNamespaceDeclaration(m) if m.declare => type_like("declare"),
        Statement::TSExternalModuleDeclaration(m) if m.declare => type_like("declare module"),
        Statement::TSGlobalDeclaration(_) => type_like("declare global"),
        Statement::ExportDeclaration(e) => declaration(&e.declaration, e.span, ctx),
        Statement::ExportNamedDeclaration(e) => {
            // `export { a, b }`: live bindings, evaluated nowhere: free to move.
            let mut info = Info::barrier(label(s, e.span));
            info.role = Some(Role::DefaultExport);
            info
        }
        Statement::ExportDefaultDeclaration(e) => match &e.declaration {
            ExportDefaultDeclarationKind::FunctionDeclaration(f) => function_decl(f, true, e.span, ctx),
            ExportDefaultDeclarationKind::ClassDeclaration(c) => class_decl(c, true, e.span, ctx),
            ExportDefaultDeclarationKind::TSInterfaceDeclaration(t) => type_decl(&t.id, Role::Interface),
            other => {
                let Some(expr) = other.as_expression() else {
                    return Info::barrier(label(s, e.span));
                };
                let mut c = Collector::module(ctx.scoping, ctx.options);
                c.visit_expression(expr);
                let role = if ctx.kind == FileKind::Story && !is_function_expr(expr) {
                    Role::DefaultExport
                } else if ctx.main_spans.contains(&e.span.start) {
                    Role::Main
                } else {
                    Role::DefaultExport
                };
                Info {
                    role: Some(role),
                    label: "export default".into(),
                    declared: BTreeSet::new(),
                    eager: c.eager,
                    lazy: c.lazy,
                    hoisted_function: false,
                    function_like: false,
                    chains: if c.impure { CHAIN_IMPURE } else { 0 },
                    target: None,
                }
            }
        },
        Statement::ExpressionStatement(es) => expression_statement(es, ctx),
        _ => Info::barrier(label(s, stmt.span())),
    }
}

fn declaration(d: &Declaration, span: Span, ctx: &Ctx) -> Info {
    match d {
        Declaration::FunctionDeclaration(f) => function_decl(f, true, span, ctx),
        Declaration::ClassDeclaration(c) => class_decl(c, true, span, ctx),
        Declaration::VariableDeclaration(v) => variable(v, true, span, ctx),
        Declaration::TSTypeAliasDeclaration(t) => type_decl(&t.id, Role::TypeAlias),
        Declaration::TSInterfaceDeclaration(t) => type_decl(&t.id, Role::Interface),
        Declaration::TSEnumDeclaration(en) => enum_decl(en, ctx),
        Declaration::TSNamespaceDeclaration(m) if m.declare => type_like("declare"),
        _ => Info::barrier(label(ctx.source, span)),
    }
}

fn type_like(l: &str) -> Info {
    let mut info = Info::barrier(l);
    info.role = Some(Role::TypeAlias);
    info
}

fn type_decl(id: &BindingIdentifier, role: Role) -> Info {
    let mut info = Info::barrier(id.name.as_str());
    info.role = Some(role);
    // Types never run: no edges, and nothing orders after them.
    info.hoisted_function = true;
    info.declared = id.symbol_id.get().into_iter().collect();
    info
}

fn enum_decl(e: &TSEnumDeclaration, ctx: &Ctx) -> Info {
    let mut c = Collector::module(ctx.scoping, ctx.options);
    c.visit_ts_enum_declaration(e);
    let declared: BTreeSet<SymbolId> = e.id.symbol_id.get().into_iter().collect();
    Info {
        role: Some(Role::Enum),
        label: e.id.name.to_string(),
        eager: c.eager.difference(&declared).copied().collect(),
        lazy: c.lazy,
        declared,
        hoisted_function: e.declare,
        function_like: false,
        chains: if c.impure { CHAIN_IMPURE } else { 0 },
        target: None,
    }
}

fn function_decl(f: &Function, exported: bool, span: Span, ctx: &Ctx) -> Info {
    let Some(id) = &f.id else {
        // `export default function () {}`
        let mut info = Info::barrier("export default function");
        info.role = Some(if ctx.main_spans.contains(&span.start) {
            Role::Main
        } else {
            Role::DefaultExport
        });
        let mut c = Collector::module(ctx.scoping, ctx.options);
        c.visit_function(f, ScopeFlags::Function);
        info.lazy = c.lazy;
        info.hoisted_function = true;
        info.function_like = true;
        return info;
    };
    let name = id.name.as_str();
    let mut c = Collector::module(ctx.scoping, ctx.options);
    c.visit_function(f, ScopeFlags::Function);
    let role = if let Some(r) = route_role(ctx.kind, name) {
        r
    } else if f.generator && ctx.kind == FileKind::Saga {
        if is_watcher(ctx.source, f.span) {
            Role::Watcher
        } else {
            Role::Worker
        }
    } else if ctx.main_spans.contains(&span.start) || is_reducer_name(name) {
        Role::Main
    } else if is_map_props(name) {
        Role::MapProps
    } else if ctx.kind == FileKind::Story && exported {
        Role::Story
    } else if exported {
        Role::Exported
    } else {
        Role::Helper
    };
    Info {
        role: Some(role),
        label: name.to_owned(),
        declared: id.symbol_id.get().into_iter().collect(),
        eager: BTreeSet::new(),
        lazy: c.lazy.into_iter().chain(c.eager).collect(),
        hoisted_function: true,
        function_like: true,
        chains: 0,
        target: None,
    }
}

fn is_component_class(c: &Class) -> bool {
    c.heritage
        .as_ref()
        .and_then(|h| callee_path(&h.expression))
        .is_some_and(|p| {
            matches!(
                p.as_str(),
                "Component" | "PureComponent" | "React.Component" | "React.PureComponent"
            )
        })
}

fn class_decl(cl: &Class, exported: bool, span: Span, ctx: &Ctx) -> Info {
    let mut c = Collector::module(ctx.scoping, ctx.options);
    c.visit_class(cl);
    let declared: BTreeSet<SymbolId> = cl
        .id
        .as_ref()
        .and_then(|i| i.symbol_id.get())
        .into_iter()
        .collect();
    let name = cl.id.as_ref().map_or("class".to_owned(), |i| i.name.to_string());
    let role = if is_component_class(cl) || ctx.main_spans.contains(&span.start) {
        Role::Main
    } else if exported {
        Role::Exported
    } else {
        Role::Helper
    };
    Info {
        role: Some(role),
        label: name,
        eager: c.eager.difference(&declared).copied().collect(),
        lazy: c.lazy,
        declared,
        hoisted_function: false,
        function_like: false,
        chains: if c.impure || !cl.decorators.is_empty() {
            CHAIN_IMPURE
        } else {
            0
        },
        target: None,
    }
}

/// The local symbol an expression wraps: `memo(X)`, `connect(a, b)(X)`, `withTheme(X)`.
fn wrapped_symbol(expr: &Expression, scoping: &Scoping) -> Option<SymbolId> {
    let Expression::CallExpression(call) = expr.get_inner_expression() else {
        return None;
    };
    let first = call.arguments.first()?.as_expression()?;
    match first.get_inner_expression() {
        Expression::Identifier(id) => id
            .reference_id
            .get()
            .and_then(|r| scoping.get_reference(r).symbol_id()),
        _ => None,
    }
}

fn is_styles_init(expr: &Expression) -> bool {
    let path = match expr.get_inner_expression() {
        Expression::CallExpression(c) => callee_path(&c.callee),
        Expression::TaggedTemplateExpression(t) => match t.tag.get_inner_expression() {
            Expression::CallExpression(c) => callee_path(&c.callee),
            other => callee_path(other),
        },
        _ => None,
    };
    path.is_some_and(|p| {
        p == "StyleSheet.create"
            || p == "styled"
            || p.starts_with("styled.")
            || p == "css"
            || p == "cva"
            || p == "tv"
            || p == "makeStyles"
            || p == "createStyles"
    })
}

fn is_main_init(expr: &Expression) -> bool {
    let Expression::CallExpression(c) = expr.get_inner_expression() else {
        return false;
    };
    callee_path(&c.callee).is_some_and(|p| {
        matches!(
            p.as_str(),
            "createSlice" | "createApi" | "createReducer" | "configureStore" | "createStore" | "create"
        )
    })
}

/// `slice.actions`, `api`, `slice` — the root identifier of a member chain.
fn root_symbol(expr: &Expression, scoping: &Scoping) -> Option<SymbolId> {
    match expr.get_inner_expression() {
        Expression::Identifier(id) => id
            .reference_id
            .get()
            .and_then(|r| scoping.get_reference(r).symbol_id()),
        Expression::StaticMemberExpression(m) => root_symbol(&m.object, scoping),
        _ => None,
    }
}

fn variable(v: &VariableDeclaration, exported: bool, span: Span, ctx: &Ctx) -> Info {
    // Svelte state is `let count = $state(0)`; `let` with a rune moves like a `const`.
    let rune_let = ctx.kind == FileKind::Svelte
        && v.kind == VariableDeclarationKind::Let
        && v.declarations.iter().all(|d| {
            d.init
                .as_ref()
                .and_then(call_name)
                .is_some_and(|n| framework_role(ctx.kind, &n).is_some())
        });
    // Tests declare shared fields with `let` (`let cart;`, assigned in a `beforeEach`): they move
    // like a `const`.
    let test_let = ctx.kind == FileKind::Test && v.kind == VariableDeclarationKind::Let;
    if (v.kind != VariableDeclarationKind::Const && !rune_let && !test_let) || v.declare {
        return if v.declare {
            type_like("declare")
        } else {
            Info::barrier(label(ctx.source, v.span))
        };
    }
    let mut c = Collector::module(ctx.scoping, ctx.options);
    let mut declared = BTreeSet::new();
    let mut roles = Vec::new();
    let mut function_like = true;
    let mut target = None;
    let mut chains = 0;
    for d in &v.declarations {
        for b in d.id.get_binding_identifiers() {
            declared.extend(b.symbol_id.get());
        }
        let Some(init) = &d.init else {
            if test_let {
                roles.push(Role::Constant);
                function_like = false;
                continue;
            }
            return Info::barrier(label(ctx.source, v.span));
        };
        let name = d.id.get_identifier_name().map(|n| n.to_string());
        let is_fn = is_function_expr(init);
        function_like &= is_fn;
        let framework = call_name(init).and_then(|n| framework_role(ctx.kind, &n));
        let role = if let Some((r, ch)) = framework {
            chains |= ch;
            r
        } else if let Some(r) = name.as_deref().and_then(|n| route_role(ctx.kind, n)) {
            r
        } else if ctx.main_spans.contains(&span.start) {
            Role::Main
        } else if ctx.kind == FileKind::Story && name.as_deref() == Some("meta") {
            Role::StoryMeta
        } else if ctx.kind == FileKind::Story && exported {
            Role::Story
        } else if is_styles_init(init) {
            Role::Styles
        } else if name.as_deref().is_some_and(is_map_props) {
            Role::MapProps
        } else if is_main_init(init) || name.as_deref().is_some_and(|n| is_fn && is_reducer_name(n)) {
            Role::Main
        } else if let Some(sym) = wrapped_symbol(init, ctx.scoping) {
            target = Some(sym);
            Role::Wrappers
        } else if matches!(d.id, BindingPattern::ObjectPattern(_))
            && root_symbol(init, ctx.scoping).is_some()
            && !is_fn
        {
            // `export const { a, b } = slice.actions`, `export const { useGetQuery } = api`.
            target = root_symbol(init, ctx.scoping);
            Role::SliceOutputs
        } else if is_fn && exported {
            Role::Exported
        } else if is_fn {
            Role::Helper
        } else {
            Role::Constant
        };
        roles.push(role);
        c.visit_variable_declarator(d);
    }
    let role = if roles.windows(2).all(|w| w[0] == w[1]) {
        roles[0]
    } else {
        Role::Constant
    };
    let label = match (v.declarations.len(), v.declarations[0].id.get_identifier_name()) {
        (1, Some(n)) => n.to_string(),
        _ => label(ctx.source, v.declarations[0].id.span()),
    };
    let eager: BTreeSet<SymbolId> = c.eager.difference(&declared).copied().collect();
    Info {
        role: Some(role),
        label,
        eager,
        lazy: c.lazy.difference(&declared).copied().collect(),
        declared,
        hoisted_function: false,
        function_like,
        // Framework primitives (`ref`, `computed`, `$state`) are not side effects to keep in order.
        chains: if chains != 0
            || roles
                .iter()
                .any(|r| matches!(r, Role::Macro | Role::State | Role::Computed))
        {
            chains
        } else if c.impure {
            CHAIN_IMPURE
        } else {
            0
        },
        target,
    }
}

/// Role of a test-runner call (Jest, Vitest, Mocha BDD and TDD, Jasmine, Cypress, Playwright).
/// `has_fn`: the call is given a function; Mocha's `before` / `setup` … are hooks only then.
fn test_call_role(path: &str, has_fn: bool) -> Option<(Role, u32)> {
    let base = path.split('.').next().unwrap_or(path);
    let hook = |role, chain| Some((role, chain));
    match path {
        "jest.mock" | "vi.mock" | "jest.unmock" | "vi.unmock" | "jest.doMock" | "vi.doMock" => {
            hook(Role::Mock, CHAIN_MOCK)
        }
        // Playwright options apply to the whole file or `describe`, wherever they stand.
        "test.use" | "test.describe.configure" => hook(Role::Mock, CHAIN_MOCK),
        "beforeAll" | "test.beforeAll" => hook(Role::HooksBeforeAll, CHAIN_BEFORE_ALL),
        "beforeEach" | "test.beforeEach" => hook(Role::HooksBefore, CHAIN_BEFORE),
        "afterEach" | "test.afterEach" => hook(Role::HooksAfter, CHAIN_AFTER),
        "afterAll" | "test.afterAll" => hook(Role::HooksAfterAll, CHAIN_AFTER_ALL),
        "before" | "suiteSetup" if has_fn => hook(Role::HooksBeforeAll, CHAIN_BEFORE_ALL),
        "setup" if has_fn => hook(Role::HooksBefore, CHAIN_BEFORE),
        "teardown" if has_fn => hook(Role::HooksAfter, CHAIN_AFTER),
        "after" | "suiteTeardown" if has_fn => hook(Role::HooksAfterAll, CHAIN_AFTER_ALL),
        "before" | "after" | "setup" | "teardown" | "suiteSetup" | "suiteTeardown" => None,
        // `test.step`, `test.info`, `test.expect`: only inside tests; keep them where they are.
        _ if path.starts_with("test.") && !is_test_or_describe_path(path) => None,
        _ if matches!(
            base,
            "describe"
                | "it"
                | "test"
                | "fdescribe"
                | "xdescribe"
                | "fit"
                | "xit"
                | "xtest"
                | "context"
                | "xcontext"
                | "specify"
                | "xspecify"
                | "suite"
                | "bench"
        ) =>
        {
            Some((Role::Tests, CHAIN_TESTS | CHAIN_IMPURE))
        }
        _ => None,
    }
}

/// `test.only`, `test.skip`, `test.describe.serial`, … : a test or a group, not a `test.*` helper.
fn is_test_or_describe_path(path: &str) -> bool {
    let mut parts = path.split('.');
    parts.next();
    parts.all(|p| {
        matches!(
            p,
            "describe"
                | "only"
                | "skip"
                | "todo"
                | "fixme"
                | "fail"
                | "failing"
                | "slow"
                | "concurrent"
                | "serial"
                | "parallel"
                | "each"
                | "for"
                | "sequential"
                | "shuffle"
                | "runIf"
                | "skipIf"
        )
    })
}

/// `describe(…)`, `context(…)`, `suite(…)`, `test.describe(…)`, `describe.each(t)(…)`: a group
/// whose body is ordered too.
fn is_describe_path(path: &str) -> bool {
    let mut parts = path.split('.');
    match parts.next() {
        Some("describe" | "fdescribe" | "xdescribe" | "context" | "xcontext" | "suite") => true,
        Some("test") => parts.next() == Some("describe") && path != "test.describe.configure",
        _ => false,
    }
}

/// The call is given a function (a hook body), not just values.
fn has_function_arg(call: &CallExpression) -> bool {
    call.arguments.iter().any(|a| {
        matches!(
            a.as_expression(),
            Some(Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_))
        )
    })
}

/// The callee path of a test call, looking through `describe.each(table)(…)`.
fn test_call_path(call: &CallExpression) -> Option<String> {
    match call.callee.get_inner_expression() {
        Expression::CallExpression(inner) => callee_path(&inner.callee),
        other => callee_path(other),
    }
}

fn expression_statement(es: &ExpressionStatement, ctx: &Ctx) -> Info {
    let s = ctx.source;
    // `X.displayName = …`, `X.Header = Header`.
    if let Expression::AssignmentExpression(a) = &es.expression
        && a.operator == AssignmentOperator::Assign
        && let AssignmentTarget::StaticMemberExpression(m) = &a.left
        && let Expression::Identifier(obj) = &m.object
        && let Some(sym) = obj
            .reference_id
            .get()
            .and_then(|r| ctx.scoping.get_reference(r).symbol_id())
    {
        let mut c = Collector::module(ctx.scoping, ctx.options);
        c.visit_expression(&a.right);
        return Info {
            role: Some(Role::Statics),
            label: format!("{}.{}", obj.name, m.property.name),
            declared: BTreeSet::new(),
            // Reading `X` to set a property does not call it: ordered after `X` by an edge, not by
            // promotion through `X`'s body.
            eager: c.eager.into_iter().filter(|e| *e != sym).collect(),
            lazy: c.lazy,
            hoisted_function: false,
            function_like: false,
            chains: if c.impure { CHAIN_IMPURE } else { 0 },
            target: Some(sym),
        };
    }
    if let Expression::CallExpression(call) = &es.expression
        && let Some(name) = call_name(&es.expression)
        && let Some((role, chains)) = framework_role(ctx.kind, &name)
    {
        let mut c = Collector::module(ctx.scoping, ctx.options);
        c.visit_call_expression(call);
        return Info {
            role: Some(role),
            label: label(s, es.span),
            declared: BTreeSet::new(),
            eager: c.eager,
            lazy: c.lazy,
            hoisted_function: false,
            function_like: false,
            chains,
            target: None,
        };
    }
    if ctx.kind == FileKind::Test
        && let Expression::CallExpression(call) = &es.expression
        && let Some(path) = test_call_path(call)
        && let Some((role, chains)) = test_call_role(&path, has_function_arg(call))
    {
        let mut c = Collector::module(ctx.scoping, ctx.options);
        c.lazy_callees = TEST_CALLBACK_LAZY;
        c.visit_call_expression(call);
        return Info {
            role: Some(role),
            label: label(s, es.span),
            declared: BTreeSet::new(),
            eager: c.eager,
            lazy: c.lazy,
            hoisted_function: false,
            function_like: false,
            chains,
            target: None,
        };
    }
    Info::barrier(label(s, es.span))
}

// ---------------------------------------------------------------------------------------------
// Planning

pub(crate) struct ModulePlan {
    pub edits: Vec<(Span, String)>,
    pub findings: Vec<Finding>,
}

fn is_ignore_comment(c: &str) -> bool {
    c.contains("curator-ignore") && !c.contains("curator-ignore-file")
}

/// Reorder the statements of one list (the program body, or a `describe` block).
#[allow(clippy::too_many_arguments)]
fn plan_list(
    stmts: &[Statement],
    chunks: &[Chunk],
    first_is_file_start: bool,
    ctx: &Ctx,
    comments: &[Span],
    order: &[Vec<Role>],
    scope: &str,
    plan: &mut ModulePlan,
) {
    let source = ctx.source;
    let mut infos: Vec<Info> = stmts
        .iter()
        .zip(chunks)
        .map(|(stmt, chunk)| {
            let ignored = leading_comments(source, comments, chunk.stmt.start, Some(chunk.start))
                .any(|c| is_ignore_comment(text(source, c)));
            if ignored {
                Info::barrier("curator-ignore")
            } else {
                classify(stmt, ctx)
            }
        })
        .collect();
    // The first statement's comments are the file header: they never move.
    let mut chunks: Vec<Chunk> = chunks.to_vec();
    if first_is_file_start && let Some(c) = chunks.first_mut() {
        c.start = c.stmt.start;
    }

    // Who declares what (for attaching and promotion).
    let mut declarer: BTreeMap<SymbolId, usize> = BTreeMap::new();
    for (i, info) in infos.iter().enumerate() {
        for d in &info.declared {
            declarer.insert(*d, i);
        }
    }
    // Statics / wrappers of something that is not a component in this list do not move.
    for i in 0..infos.len() {
        let role = infos[i].role;
        if matches!(role, Some(Role::Statics) | Some(Role::Wrappers)) {
            let owner = infos[i].target.and_then(|t| declarer.get(&t).copied());
            let owner_ok = owner
                .is_some_and(|o| matches!(infos[o].role, Some(Role::Main) | Some(Role::Wrappers)) && o < i);
            if !owner_ok {
                infos[i].role = if role == Some(Role::Wrappers) {
                    Some(Role::Constant)
                } else {
                    None
                };
            } else if role == Some(Role::Wrappers)
                && let Some(t) = infos[i].target
            {
                // `memo(X)` does not call component `X`: ordered after it by an edge instead of by
                // promotion through its body.
                infos[i].eager.remove(&t);
            }
        }
        if infos[i].role == Some(Role::SliceOutputs) {
            let owner = infos[i].target.and_then(|t| declarer.get(&t).copied());
            if !owner.is_some_and(|o| infos[o].role == Some(Role::Main)) {
                infos[i].role = Some(Role::Constant);
            }
        }
    }

    // Promotion (§7.2): using a function eagerly uses what it uses.
    let function_of: BTreeMap<SymbolId, usize> = infos
        .iter()
        .enumerate()
        .filter(|(_, i)| i.function_like)
        .flat_map(|(k, i)| i.declared.iter().map(move |d| (*d, k)))
        .collect();
    let eager: Vec<BTreeSet<SymbolId>> = (0..infos.len())
        .map(|i| {
            let mut result = infos[i].eager.clone();
            let mut seen = BTreeSet::new();
            let mut work: Vec<SymbolId> = result.iter().copied().collect();
            while let Some(sym) = work.pop() {
                if let Some(&f) = function_of.get(&sym)
                    && f != i
                    && seen.insert(f)
                {
                    for n in infos[f].lazy.iter().chain(&infos[f].eager) {
                        if result.insert(*n) {
                            work.push(*n);
                        }
                    }
                }
            }
            result
        })
        .collect();

    let mut segment: Vec<usize> = Vec::new();
    let flush = |segment: &mut Vec<usize>, plan: &mut ModulePlan| {
        if segment.len() >= 2 {
            sort_segment(segment, &infos, &eager, &chunks, order, ctx, scope, plan);
        }
        segment.clear();
    };
    for (i, info) in infos.iter().enumerate() {
        if info.role.is_some() {
            segment.push(i);
        } else {
            flush(&mut segment, plan);
        }
    }
    flush(&mut segment, plan);
}

/// `describe` blocks: order their own hooks and tests (a separate pass: its edits sit inside
/// top-level statements that the module pass may move).
fn plan_describe_blocks(
    stmts: &[Statement],
    level: usize,
    ctx: &Ctx,
    comments: &[Span],
    plan: &mut ModulePlan,
) {
    let source = ctx.source;
    {
        let inner_order = vec![
            vec![Role::Mock],
            vec![Role::Constant, Role::Styles],
            vec![Role::HooksBeforeAll],
            vec![Role::HooksBefore],
            vec![Role::HooksAfter],
            vec![Role::HooksAfterAll],
            vec![Role::Tests],
            vec![
                Role::Helper,
                Role::Exported,
                Role::Main,
                Role::PropsType,
                Role::Statics,
                Role::Wrappers,
            ],
        ];
        for stmt in stmts {
            if let Statement::ExpressionStatement(es) = stmt
                && let Expression::CallExpression(call) = &es.expression
                && test_call_path(call).is_some_and(|p| is_describe_path(&p))
                && let Some(body) = call.arguments.iter().rev().find_map(|a| match a.as_expression() {
                    Some(Expression::ArrowFunctionExpression(f)) => match &f.body {
                        ArrowFunctionBody::FunctionBody(b) => Some(&**b),
                        _ => None,
                    },
                    Some(Expression::FunctionExpression(f)) => f.body.as_deref(),
                    _ => None,
                })
            {
                let name = call
                    .arguments
                    .first()
                    .and_then(|a| a.as_expression())
                    .map(|e| label(source, e.span()))
                    .unwrap_or_default();
                let mut first_from = body.span.start + 1;
                if let Some(d) = body.directives.last() {
                    first_from = first_from.max(d.span.end);
                }
                let inner = build_chunks(
                    source,
                    comments,
                    &body.statements,
                    first_from,
                    body.span.end.saturating_sub(1),
                );
                if level == 1 {
                    plan_list(
                        &body.statements,
                        &inner,
                        false,
                        ctx,
                        comments,
                        &inner_order,
                        &format!("describe {name}"),
                        plan,
                    );
                } else {
                    // Deeper blocks: one level per round, so edits never overlap.
                    plan_describe_blocks(&body.statements, level - 1, ctx, comments, plan);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sort_segment(
    segment: &[usize],
    infos: &[Info],
    eager: &[BTreeSet<SymbolId>],
    chunks: &[Chunk],
    order: &[Vec<Role>],
    ctx: &Ctx,
    scope: &str,
    plan: &mut ModulePlan,
) {
    let pos: BTreeMap<usize, usize> = segment.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let declarer: BTreeMap<SymbolId, usize> = segment
        .iter()
        .flat_map(|&i| infos[i].declared.iter().map(move |d| (*d, i)))
        .collect();

    // Attachments: Props types above their component, statics and wrappers below it.
    let main_rank = rank_of(order, Role::Main);
    let mut anchor: BTreeMap<usize, (usize, usize)> = BTreeMap::new(); // stmt → (anchor pos, sub)
    let mut extra: Vec<(usize, usize)> = Vec::new();
    let root_of = |mut i: usize| {
        // A wrapper's statics attach to the component the wrapper wraps.
        for _ in 0..4 {
            match infos[i].role {
                Some(Role::Wrappers) | Some(Role::Statics) => {
                    match infos[i].target.and_then(|t| declarer.get(&t)) {
                        Some(&o) => i = o,
                        None => break,
                    }
                }
                _ => break,
            }
        }
        i
    };
    for &i in segment {
        match infos[i].role {
            Some(Role::Main) => {
                anchor.insert(i, (pos[&i], 1));
            }
            Some(Role::Statics) | Some(Role::Wrappers) => {
                let root = root_of(i);
                if infos[root].role == Some(Role::Main) && pos.contains_key(&root) {
                    let sub = if infos[i].role == Some(Role::Wrappers) {
                        3
                    } else {
                        2
                    };
                    anchor.insert(i, (pos[&root], sub));
                }
            }
            _ => {}
        }
    }
    // A `Props` type used by exactly one component of the segment goes directly above it.
    for &i in segment {
        if !matches!(infos[i].role, Some(Role::TypeAlias) | Some(Role::Interface))
            || !infos[i].label.ends_with("Props")
        {
            continue;
        }
        let Some(&sym) = infos[i].declared.iter().next() else {
            continue;
        };
        let span_users: BTreeSet<usize> = reference_owners(ctx, sym, segment, chunks);
        let mains: Vec<usize> = span_users
            .iter()
            .copied()
            .filter(|&u| infos[u].role == Some(Role::Main))
            .collect();
        if mains.len() == 1 && span_users.len() == 1 {
            anchor.insert(i, (pos[&mains[0]], 0));
        }
    }

    // Statics and wrappers come after what they extend.
    for &i in segment {
        if matches!(infos[i].role, Some(Role::Statics) | Some(Role::Wrappers))
            && let Some(o) = infos[i].target.and_then(|t| declarer.get(&t))
        {
            extra.push((pos[o], pos[&i]));
        }
    }
    // Mutations (`X.a = …`) keep their order with every other statement that uses `X` eagerly.
    for &m in segment {
        if infos[m].role != Some(Role::Statics) {
            continue;
        }
        let Some(x) = infos[m].target else { continue };
        for &s in segment {
            if s == m || infos[s].declared.contains(&x) || !eager[s].contains(&x) {
                continue;
            }
            let (a, b) = if s < m { (s, m) } else { (m, s) };
            extra.push((pos[&a], pos[&b]));
        }
    }
    // Statics of one component keep their order.
    let mut by_target: BTreeMap<SymbolId, Vec<usize>> = BTreeMap::new();
    for &i in segment {
        if infos[i].role == Some(Role::Statics)
            && let Some(t) = infos[i].target
        {
            by_target.entry(t).or_default().push(pos[&i]);
        }
    }
    for list in by_target.values() {
        for w in list.windows(2) {
            extra.push((w[0], w[1]));
        }
    }

    let rank = |i: usize| {
        let role = infos[i].role.expect("items only");
        if anchor.contains_key(&i) {
            main_rank
        } else if role == Role::PropsType || role == Role::Statics || role == Role::Wrappers {
            rank_of(order, Role::Constant)
        } else {
            rank_of(order, role)
        }
    };
    let nodes: Vec<Node> = segment
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let (a, sub) = anchor.get(&i).copied().unwrap_or((k, 1));
            Node {
                key: (rank(i), a, sub),
                declared: &infos[i].declared,
                eager: &eager[i],
                hoisted_function: infos[i].hoisted_function,
                chains: infos[i].chains,
                label: &infos[i].label,
            }
        })
        .collect();
    let sorted = match crate::layout::sort(&nodes, &extra) {
        Ok(s) => s,
        Err(cycle) => {
            plan.findings.push(Finding::file(
                Severity::Warning,
                "cycle",
                format!("{scope}: left unchanged: statements depend on each other in a cycle ({cycle})"),
            ));
            return;
        }
    };
    let order_idx: Vec<usize> = sorted.order.iter().map(|&k| segment[k]).collect();
    let mut blocked = false;
    for &(h, needed, reason) in &sorted.hoisted {
        let (hi, ni) = (&infos[segment[h]], &infos[segment[needed]]);
        let why = match reason {
            HoistReason::Dependency => "which needs it first",
            HoistReason::Order => "to keep module-level side effects in their original order",
        };
        let what = format!(
            "{scope}: `{}` ({}) kept above `{}` ({}), {why}",
            hi.label,
            hi.role.unwrap().name(),
            ni.label,
            ni.role.unwrap().name()
        );
        plan.findings.push(match ctx.options.on_unsafe_move {
            OnUnsafeMove::Hoist => Finding::file(Severity::Info, "hoist", what),
            OnUnsafeMove::Skip => {
                blocked = true;
                Finding::file(
                    Severity::Warning,
                    "unsafe-move",
                    format!("left unchanged: {what}"),
                )
            }
            OnUnsafeMove::Error => {
                blocked = true;
                Finding::file(Severity::Error, "unsafe-move", format!("left unchanged: {what}"))
            }
        });
    }
    if blocked || order_idx == segment {
        return;
    }
    let groups: BTreeMap<usize, usize> = segment
        .iter()
        .enumerate()
        .map(|(k, &i)| (i, nodes[k].key.0))
        .collect();
    plan.edits
        .push(rebuild(ctx.source, chunks, segment, &order_idx, &|i| groups[&i]));
}

/// Statements of the segment that refer to `sym` (by span containment).
fn reference_owners(ctx: &Ctx, sym: SymbolId, segment: &[usize], chunks: &[Chunk]) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    // Whole-word occurrences of the name: cheap and exact enough for type names, which are unique
    // in a module (a shadowing local of the same name only makes the attachment more cautious).
    let name = ctx.scoping.symbol_name(sym);
    for &i in segment {
        let t = text(ctx.source, chunks[i].stmt);
        let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let declares = ctx.scoping.symbol_span(sym).start >= chunks[i].stmt.start
            && ctx.scoping.symbol_span(sym).end <= chunks[i].stmt.end;
        if declares {
            continue;
        }
        if t.match_indices(name).any(|(p, _)| {
            !t[..p].chars().next_back().is_some_and(is_word)
                && !t[p + name.len()..].chars().next().is_some_and(is_word)
        }) {
            out.insert(i);
        }
    }
    out
}

/// Plan the top-level layout of `program`. `main_spans`: start offsets of top-level statements that
/// hold a component or hook.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_module(
    path: &Path,
    source: &str,
    program: &Program,
    scoping: &Scoping,
    comments: &[Span],
    main_spans: &BTreeSet<u32>,
    options: &Options,
    level: usize,
) -> (FileKind, ModulePlan) {
    let kind = options
        .module
        .kind
        .unwrap_or_else(|| detect_kind(path, source, program));
    let mut plan = ModulePlan {
        edits: vec![],
        findings: vec![],
    };
    if kind == FileKind::Fixed || !options.module.enabled {
        return (kind, plan);
    }
    let ctx = Ctx {
        source,
        scoping,
        options,
        kind,
        main_spans,
    };
    let mut first_from = program.hashbang.as_ref().map_or(0, |h| h.span.end);
    if let Some(d) = program.directives.last() {
        first_from = first_from.max(d.span.end);
    }
    let chunks = build_chunks(source, comments, &program.body, first_from, program.span.end);
    if level > 0 {
        if kind == FileKind::Test && options.module.test_blocks {
            plan_describe_blocks(&program.body, level, &ctx, comments, &mut plan);
        }
        return (kind, plan);
    }
    let order = order_for(kind, options);
    plan_list(
        &program.body,
        &chunks,
        true,
        &ctx,
        comments,
        &order,
        "module",
        &mut plan,
    );
    (kind, plan)
}

/// Verification for a reordering: the same lines (trimmed, blank lines ignored), only in another
/// order. Whole statements move with their comments, so nothing else may differ.
pub(crate) fn line_fingerprint(source: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = source.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.sort_unstable();
    lines
}

/// Kind of a file, for reports.
pub fn file_kind(path: &Path, source: &str) -> Option<FileKind> {
    let st = crate::parse::source_type_for(path)?;
    let allocator = Allocator::default();
    let program = Parser::new(&allocator, source, st).parse().program;
    Some(detect_kind(path, source, &program))
}
