//! Per-statement analysis of a component / hook body: section, declared names, and
//! references split into eager (evaluated when the statement runs) and lazy (inside a
//! function that is not called while the statement runs). DESIGN §7.2.
//!
//! References are resolved with `oxc_semantic`, so a callback parameter or an inner `const`
//! that shadows a body-level name creates no false ordering edge. Unresolved references
//! (globals, imports' members) never refer to a body statement and are ignored.

use std::collections::BTreeSet;

use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeFlags;

use crate::options::Options;
use crate::sections::{Section, has_lazy_callbacks, hook_info, is_hook_name, is_pure_call};

/// How a statement takes part in sorting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Movable inside its segment, sorted into `Section`.
    Item(Section),
    /// Never moves; nothing crosses it (DESIGN §7.1).
    Barrier,
}

#[derive(Debug, Clone)]
pub struct StmtInfo {
    pub placement: Placement,
    /// Short label for reports, e.g. `[count, setCount]` or `useEffect`.
    pub label: String,
    pub declared: BTreeSet<SymbolId>,
    pub eager: BTreeSet<SymbolId>,
    pub lazy: BTreeSet<SymbolId>,
    /// `function f() {}`: hoisted, so referencing it needs no ordering edge.
    pub hoisted_function: bool,
    /// Declares a function (declaration, `const f = () => …`, `useCallback`): if referenced
    /// eagerly, its lazy references become eager for the referrer.
    pub function_like: bool,
    pub registers_effects: bool,
    pub render_side_effects: bool,
}

impl StmtInfo {
    fn barrier(label: impl Into<String>) -> Self {
        StmtInfo {
            placement: Placement::Barrier,
            label: label.into(),
            declared: BTreeSet::new(),
            eager: BTreeSet::new(),
            lazy: BTreeSet::new(),
            hoisted_function: false,
            function_like: false,
            registers_effects: false,
            render_side_effects: false,
        }
    }

    pub fn section(&self) -> Option<Section> {
        match self.placement {
            Placement::Item(s) => Some(s),
            Placement::Barrier => None,
        }
    }
}

/// Address of an AST node, used to mark specific function nodes as lazy.
fn addr<T>(node: &T) -> usize {
    node as *const T as usize
}

/// The function node (arrow or function expression) an expression is, if any.
fn function_addr(expr: &Expression) -> Option<usize> {
    match expr.get_inner_expression() {
        Expression::ArrowFunctionExpression(f) => Some(addr(&**f)),
        Expression::FunctionExpression(f) => Some(addr(&**f)),
        _ => None,
    }
}

fn is_function_expr(expr: &Expression) -> bool {
    function_addr(expr).is_some()
}

/// A function literal, or a call to a hook that takes one later (`useCallback(…)`).
fn wraps_function(expr: &Expression, options: &Options) -> bool {
    is_function_expr(expr)
        || matches!(expr.get_inner_expression(), Expression::CallExpression(c)
            if c.callee_name().is_some_and(|n| has_lazy_callbacks(n, options)))
}

/// Collects references of one statement, eager vs lazy. Type-only references are ignored: they
/// never run.
pub(crate) struct Collector<'s> {
    scoping: &'s Scoping,
    options: &'s Options,
    pub(crate) lazy_fns: Vec<usize>,
    lazy_depth: u32,
    pub(crate) eager: BTreeSet<SymbolId>,
    pub(crate) lazy: BTreeSet<SymbolId>,
    impure_call: bool,
    /// Module level: a function literal is lazy unless something calls it while the statement runs
    /// (an argument to a call or `new`, an IIFE), and side effects are judged by the full callee path.
    module_mode: bool,
    eager_fns: Vec<usize>,
    /// Callee paths whose function arguments run later (test callbacks: `it`, `beforeEach`, …).
    pub(crate) lazy_callees: &'static [&'static str],
    /// Module level: the statement may have side effects when it runs.
    pub(crate) impure: bool,
}

/// Module-level calls whose function arguments run later, not while the module loads.
pub(crate) const MODULE_LAZY_CALLEES: &[&str] = &[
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
];

/// `a`, `a.b.c` for identifiers and static member chains.
pub(crate) fn callee_path(expr: &Expression) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::Identifier(id) => Some(id.name.to_string()),
        Expression::StaticMemberExpression(m) => {
            Some(format!("{}.{}", callee_path(&m.object)?, m.property.name))
        }
        _ => None,
    }
}

/// Module-level calls known to have no side effects worth ordering (§7.1).
fn is_pure_module_call(path: &str) -> bool {
    const EXACT: &[&str] = &[
        "StyleSheet.create",
        "StyleSheet.compose",
        "StyleSheet.flatten",
        "Platform.select",
        "Dimensions.get",
        "createContext",
        "React.createContext",
        "memo",
        "React.memo",
        "forwardRef",
        "React.forwardRef",
        "lazy",
        "React.lazy",
        "createSlice",
        "createAction",
        "createAsyncThunk",
        "createReducer",
        "createSelector",
        "createStructuredSelector",
        "createEntityAdapter",
        "createApi",
        "fetchBaseQuery",
        "combineReducers",
        "css",
        "keyframes",
        "cva",
        "tv",
        "atom",
        "Object.freeze",
        "Object.keys",
        "Object.values",
        "Object.entries",
        "Object.fromEntries",
        "Array.from",
        "Array.isArray",
        "Array.of",
        "JSON.parse",
        "JSON.stringify",
        "Number",
        "String",
        "Boolean",
        "Symbol",
        "Symbol.for",
        "BigInt",
        "parseInt",
        "parseFloat",
        "Animated.createAnimatedComponent",
        "createNativeStackNavigator",
        "createStackNavigator",
        "createBottomTabNavigator",
        "createDrawerNavigator",
        "createMaterialTopTabNavigator",
        "createNavigationContainerRef",
        "defineMessages",
        "msg",
        "Map",
        "Set",
        "WeakMap",
        "WeakSet",
        "RegExp",
        "Error",
        "Animated.Value",
        "Animated.ValueXY",
    ];
    const METHODS: &[&str] = &[
        "map",
        "filter",
        "find",
        "findIndex",
        "some",
        "every",
        "reduce",
        "includes",
        "slice",
        "concat",
        "join",
        "split",
        "trim",
        "toString",
        "toUpperCase",
        "toLowerCase",
        "replace",
        "keys",
        "values",
        "entries",
        "flat",
        "flatMap",
        "indexOf",
        "startsWith",
        "endsWith",
        "padStart",
        "padEnd",
    ];
    EXACT.contains(&path)
        || path.starts_with("Math.")
        || path.starts_with("z.")
        || path.starts_with("yup.")
        || path.starts_with("Yup.")
        || path == "styled"
        || path.starts_with("styled.")
        || path.rsplit_once('.').is_some_and(|(_, m)| METHODS.contains(&m))
}

impl<'s> Collector<'s> {
    fn new(scoping: &'s Scoping, options: &'s Options) -> Self {
        Collector {
            scoping,
            options,
            lazy_fns: Vec::new(),
            lazy_depth: 0,
            eager: BTreeSet::new(),
            lazy: BTreeSet::new(),
            impure_call: false,
            module_mode: false,
            eager_fns: Vec::new(),
            lazy_callees: &[],
            impure: false,
        }
    }

    /// A collector for a top-level statement.
    pub(crate) fn module(scoping: &'s Scoping, options: &'s Options) -> Self {
        Collector {
            module_mode: true,
            lazy_callees: MODULE_LAZY_CALLEES,
            ..Collector::new(scoping, options)
        }
    }

    fn function_is_lazy(&self, a: usize) -> bool {
        self.lazy_fns.contains(&a) || (self.module_mode && !self.eager_fns.contains(&a))
    }

    fn enter_fn(&mut self, a: usize) -> bool {
        let lazy = self.function_is_lazy(a);
        if lazy {
            self.lazy_depth += 1;
        }
        lazy
    }
}

impl<'a> Visit<'a> for Collector<'_> {
    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let Some(reference) = it.reference_id.get().map(|r| self.scoping.get_reference(r)) else {
            return;
        };
        if !reference.is_value() || reference.flags().is_value_as_type() {
            return;
        }
        let Some(symbol) = reference.symbol_id() else {
            return;
        };
        if self.lazy_depth > 0 {
            self.lazy.insert(symbol);
        } else {
            self.eager.insert(symbol);
        }
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if self.module_mode {
            let path = callee_path(&it.callee);
            let lazy_args = path.as_deref().is_some_and(|p| self.lazy_callees.contains(&p));
            for arg in &it.arguments {
                if let Some(a) = arg.as_expression().and_then(function_addr) {
                    if lazy_args {
                        self.lazy_fns.push(a);
                    } else {
                        self.eager_fns.push(a);
                    }
                }
            }
            // `(() => …)()`, `(function () {}).call(this)`.
            let callee = it.callee.get_inner_expression();
            if let Some(a) = function_addr(callee) {
                self.eager_fns.push(a);
            } else if let Expression::StaticMemberExpression(m) = callee
                && let Some(a) = function_addr(&m.object)
            {
                self.eager_fns.push(a);
            }
            if self.lazy_depth == 0 && !path.as_deref().is_some_and(is_pure_module_call) {
                self.impure = true;
            }
            walk::walk_call_expression(self, it);
            return;
        }
        let callee = it.callee_name();
        if let Some(name) = callee
            && has_lazy_callbacks(name, self.options)
        {
            for arg in &it.arguments {
                if let Some(a) = arg.as_expression().and_then(function_addr) {
                    self.lazy_fns.push(a);
                }
            }
        }
        if self.lazy_depth == 0 && !callee.is_some_and(|n| is_hook_name(n) || is_pure_call(n)) {
            self.impure_call = true;
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        if self.module_mode {
            for arg in &it.arguments {
                if let Some(a) = arg.as_expression().and_then(function_addr) {
                    self.eager_fns.push(a);
                }
            }
            if self.lazy_depth == 0
                && !callee_path(&it.callee)
                    .as_deref()
                    .is_some_and(is_pure_module_call)
            {
                self.impure = true;
            }
        }
        walk::walk_new_expression(self, it);
    }

    fn visit_tagged_template_expression(&mut self, it: &TaggedTemplateExpression<'a>) {
        if self.module_mode && self.lazy_depth == 0 {
            // styled.View`…`, styled(Button)`…`, css`…`.
            let tag = match it.tag.get_inner_expression() {
                Expression::CallExpression(c) => callee_path(&c.callee),
                other => callee_path(other),
            };
            if !tag.as_deref().is_some_and(is_pure_module_call) {
                self.impure = true;
            }
        }
        walk::walk_tagged_template_expression(self, it);
    }

    fn visit_await_expression(&mut self, it: &AwaitExpression<'a>) {
        if self.lazy_depth == 0 {
            self.impure = true;
        }
        walk::walk_await_expression(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        // Instance fields run on construction, not when the class is defined.
        if it.r#static {
            walk::walk_property_definition(self, it);
            return;
        }
        for d in &it.decorators {
            self.visit_decorator(d);
        }
        self.visit_property_key(&it.key);
        if let Some(v) = &it.value {
            self.lazy_depth += 1;
            self.visit_expression(v);
            self.lazy_depth -= 1;
        }
    }

    fn visit_jsx_attribute_value(&mut self, it: &JSXAttributeValue<'a>) {
        // Props such as `onPress={() => …}` are not called while the element is created.
        if let JSXAttributeValue::ExpressionContainer(c) = it
            && let Some(e) = c.expression.as_expression()
            && let Some(a) = function_addr(e)
        {
            self.lazy_fns.push(a);
        }
        walk::walk_jsx_attribute_value(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        let lazy = self.enter_fn(addr(it));
        walk::walk_function(self, it, flags);
        if lazy {
            self.lazy_depth -= 1;
        }
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        let lazy = self.enter_fn(addr(it));
        walk::walk_arrow_function_expression(self, it);
        if lazy {
            self.lazy_depth -= 1;
        }
    }
}

/// Symbols bound by a pattern (`a`, `[a, b]`, `{ a: { b } }`).
fn binding_symbols(pattern: &BindingPattern) -> BTreeSet<SymbolId> {
    pattern
        .get_binding_identifiers()
        .iter()
        .filter_map(|b| b.symbol_id.get())
        .collect()
}

fn is_render_name(name: &str) -> bool {
    name.strip_prefix("render")
        .is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_uppercase() || c == '_'))
}

fn is_pascal_case(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
}

/// Section for a function-valued binding: `render*` and inline components → render, else handlers.
fn function_section(name: &str) -> Section {
    if is_render_name(name) || is_pascal_case(name) {
        Section::Render
    } else {
        Section::Handlers
    }
}

/// The hook called by an expression, looking through `await`-free wrappers like `as`.
fn hook_call<'b, 'a>(expr: &'b Expression<'a>) -> Option<(&'b CallExpression<'a>, &'b str)> {
    match expr.get_inner_expression() {
        Expression::CallExpression(call) => {
            let name = call.callee_name()?;
            is_hook_name(name).then_some((call, name))
        }
        _ => None,
    }
}

fn label_of(source: &str, span: oxc_span::Span) -> String {
    let text = &source[span.start as usize..span.end as usize];
    let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() > 40 {
        format!("{}…", one_line.chars().take(39).collect::<String>())
    } else {
        one_line
    }
}

/// Analyse one statement of a component / hook body.
///
/// `props_names`: the props parameter when it is a plain identifier, and the rest element of a
/// destructured props parameter (`({ a, ...rest })`).
pub fn analyze_statement(
    stmt: &Statement,
    source: &str,
    scoping: &Scoping,
    props_names: &[String],
    options: &Options,
) -> StmtInfo {
    match stmt {
        Statement::VariableDeclaration(decl) => analyze_variable(decl, source, scoping, props_names, options),
        Statement::FunctionDeclaration(func) => {
            let Some(id) = &func.id else {
                return StmtInfo::barrier("function");
            };
            let name = id.name.as_str();
            let mut c = Collector::new(scoping, options);
            c.lazy_fns.push(addr(&**func));
            c.visit_function(func, ScopeFlags::Function);
            StmtInfo {
                placement: Placement::Item(function_section(name)),
                label: name.to_owned(),
                declared: id.symbol_id.get().into_iter().collect(),
                eager: c.eager,
                lazy: c.lazy,
                hoisted_function: true,
                function_like: true,
                registers_effects: false,
                render_side_effects: false,
            }
        }
        Statement::ExpressionStatement(es) => {
            // Only bare hook calls move (`useEffect(…)`, `useFocusEffect(…)`, `useCustom()`).
            let Some((call, name)) = hook_call(&es.expression) else {
                return StmtInfo::barrier(label_of(source, es.span));
            };
            let info = hook_info(name, options).expect("hook name");
            let mut c = Collector::new(scoping, options);
            c.visit_call_expression(call);
            StmtInfo {
                placement: Placement::Item(info.section),
                label: name.to_owned(),
                declared: BTreeSet::new(),
                eager: c.eager,
                lazy: c.lazy,
                hoisted_function: false,
                function_like: false,
                registers_effects: info.registers_effects,
                render_side_effects: info.render_side_effects || (c.impure_call && !info.unknown),
            }
        }
        other => StmtInfo::barrier(statement_kind(other)),
    }
}

fn statement_kind(stmt: &Statement) -> &'static str {
    match stmt {
        Statement::ReturnStatement(_) => "return",
        Statement::IfStatement(_) => "if",
        Statement::TryStatement(_) => "try",
        Statement::SwitchStatement(_) => "switch",
        Statement::ForStatement(_) | Statement::ForInStatement(_) | Statement::ForOfStatement(_) => "for",
        Statement::WhileStatement(_) | Statement::DoWhileStatement(_) => "while",
        Statement::ThrowStatement(_) => "throw",
        Statement::BlockStatement(_) => "block",
        _ => "statement",
    }
}

fn analyze_variable(
    decl: &VariableDeclaration,
    source: &str,
    scoping: &Scoping,
    props_names: &[String],
    options: &Options,
) -> StmtInfo {
    // `let` / `var` bindings may be reassigned by later statements: never move them.
    if decl.kind != VariableDeclarationKind::Const {
        return StmtInfo::barrier(label_of(source, decl.span));
    }
    let mut declared = BTreeSet::new();
    let mut c = Collector::new(scoping, options);
    let mut section: Option<Section> = None;
    let mut function_like = false;
    let mut registers_effects = false;
    let mut render_side_effects = false;
    let mut unknown_hook = false;

    for d in &decl.declarations {
        declared.extend(binding_symbols(&d.id));
        let Some(init) = &d.init else {
            return StmtInfo::barrier(label_of(source, decl.span));
        };
        let simple_name = d.id.get_identifier_name().map(|n| n.as_str().to_owned());

        let this_section = if let Some((call, hook)) = hook_call(init) {
            let mut info = hook_info(hook, options).expect("hook name");
            registers_effects |= info.registers_effects;
            render_side_effects |= info.render_side_effects;
            unknown_hook |= info.unknown;
            // `usePreventDoubleTap(useCallback(…))`, `useThrottle(() => …)`: an unknown hook that
            // wraps a function makes a handler. Its callback still counts as eager.
            if info.unknown
                && call
                    .arguments
                    .first()
                    .and_then(|a| a.as_expression())
                    .is_some_and(|e| wraps_function(e, options))
            {
                info.section = Section::Handlers;
            }
            if info.section == Section::Handlers {
                function_like = true;
            }
            match (&simple_name, info.section) {
                // `const renderItem = useCallback(…)` → render.
                (Some(n), Section::Handlers) => function_section(n),
                (_, s) => s,
            }
        } else if is_function_expr(init) {
            // `const onPress = () => …`: the body runs later.
            if let Some(a) = function_addr(init) {
                c.lazy_fns.push(a);
            }
            function_like = true;
            simple_name.as_deref().map_or(Section::Handlers, function_section)
        } else if matches!(init.get_inner_expression(), Expression::Identifier(id) if props_names.iter().any(|p| p == id.name.as_str()))
        {
            Section::Props
        } else {
            Section::Derived
        };
        // Mixed declarators (`const a = useState(), b = 1`) sort by the latest section.
        section = Some(section.map_or(this_section, |s| s.max(this_section)));
        c.visit_variable_declarator(d);
    }
    // Default values in destructuring patterns are visited too; drop self-references.
    let eager: BTreeSet<SymbolId> = c.eager.difference(&declared).copied().collect();
    let lazy: BTreeSet<SymbolId> = c.lazy.difference(&declared).copied().collect();
    if c.impure_call && !unknown_hook {
        render_side_effects = true;
    }

    StmtInfo {
        placement: Placement::Item(section.unwrap_or(Section::Derived)),
        label: match (
            decl.declarations.len(),
            decl.declarations[0].id.get_identifier_name(),
        ) {
            (1, Some(name)) => name.as_str().to_owned(),
            _ => label_of(source, decl.declarations[0].id.span()),
        },
        declared,
        eager,
        lazy,
        hoisted_function: false,
        function_like,
        registers_effects,
        render_side_effects,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxc_allocator::Allocator;
    use oxc_parser::Parser;
    use oxc_semantic::SemanticBuilder;
    use oxc_span::SourceType;

    /// A statement's info with symbols turned back into names.
    struct Named {
        info: StmtInfo,
        eager: BTreeSet<String>,
        lazy: BTreeSet<String>,
    }

    fn analyze_body(src: &str) -> Vec<Named> {
        let alloc = Allocator::default();
        let program = Parser::new(&alloc, src, SourceType::tsx()).parse().program;
        let semantic = SemanticBuilder::new().build(&program).semantic;
        let scoping = semantic.scoping();
        let Statement::FunctionDeclaration(f) = &program.body[0] else {
            panic!("need a function")
        };
        let opts = Options::default();
        let names = |set: &BTreeSet<SymbolId>| -> BTreeSet<String> {
            set.iter().map(|s| scoping.symbol_name(*s).to_string()).collect()
        };
        f.body
            .as_ref()
            .unwrap()
            .statements
            .iter()
            .map(|s| {
                let info = analyze_statement(s, src, scoping, &["props".to_string()], &opts);
                Named {
                    eager: names(&info.eager),
                    lazy: names(&info.lazy),
                    info,
                }
            })
            .collect()
    }

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sections_and_refs() {
        let infos = analyze_body(
            r#"function A(props) {
                const { id } = props;
                const nav = useNavigation();
                const [n, setN] = useState(id);
                const total = useMemo(() => n * rate, [n]);
                useEffect(() => { track(total); }, [total]);
                const onPress = () => setN(total + 1);
                const renderRow = () => <Row onPress={() => onPress()} />;
                if (!nav) return null;
                const rate = 2;
                return <View />;
            }"#,
        );
        let sections: Vec<_> = infos.iter().map(|i| i.info.section()).collect();
        assert_eq!(
            sections,
            vec![
                Some(Section::Props),
                Some(Section::Routing),
                Some(Section::State),
                Some(Section::Derived),
                Some(Section::Effects),
                Some(Section::Handlers),
                Some(Section::Render),
                None,
                Some(Section::Derived),
                None,
            ]
        );
        assert_eq!(infos[0].eager, set(&["props"]));
        // useMemo callback is eager.
        assert_eq!(infos[3].eager, set(&["n", "rate"]));
        // useEffect callback is lazy, deps eager. Globals (`track`, `useEffect`) are not tracked.
        assert_eq!(infos[4].eager, set(&["total"]));
        assert_eq!(infos[4].lazy, set(&["total"]));
        // Handler body is lazy.
        assert_eq!(infos[5].eager, set(&[]));
        assert_eq!(infos[5].lazy, set(&["setN", "total"]));
        assert!(infos[5].info.function_like);
        // JSX attribute arrows are lazy.
        assert_eq!(infos[6].lazy, set(&["onPress"]));
    }

    #[test]
    fn shadowed_names_are_not_references() {
        let infos = analyze_body(
            r#"function A() {
                const label = format({ render: (remaining) => remaining + 1 });
                const text = useMemo(() => { const message = 'x'; return message; }, []);
                const remaining = 3;
                const message = 'y';
            }"#,
        );
        // The callback parameter and the inner `const` are other symbols with the same names:
        // no reference to the body-level `remaining` / `message`.
        assert!(infos[0].info.eager.is_disjoint(&infos[2].info.declared));
        assert!(infos[1].info.eager.is_disjoint(&infos[3].info.declared));
        assert!(infos[1].info.lazy.is_disjoint(&infos[3].info.declared));
    }

    #[test]
    fn unknown_calls_are_eager_and_impure() {
        let infos = analyze_body(
            r#"function A() {
                const x = 1;
                const format = (v) => v;
                const rows = buildRows(() => format(x));
                const label = t('title');
                let mutable = 1;
            }"#,
        );
        assert_eq!(infos[2].eager, set(&["format", "x"]));
        assert!(infos[2].info.render_side_effects);
        assert!(!infos[3].info.render_side_effects);
        assert_eq!(infos[4].info.placement, Placement::Barrier);
    }
}
