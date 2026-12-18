//! Component / hook sections and the default hook tables (DESIGN §5.1).

use serde::{Deserialize, Serialize};

use crate::options::Options;

/// A section of a function component or custom hook body, in default order.
///
/// `Props` (destructuring the props parameter) is always first and is not configurable.
/// The final `return` is not a section: it is a barrier and never moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Props,
    Routing,
    Store,
    Data,
    State,
    Derived,
    Effects,
    Handlers,
    Render,
}

impl Section {
    /// Default configurable order (everything except `Props`).
    pub const DEFAULT_ORDER: [Section; 8] = [
        Section::Routing,
        Section::Store,
        Section::Data,
        Section::State,
        Section::Derived,
        Section::Effects,
        Section::Handlers,
        Section::Render,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Props => "props",
            Section::Routing => "routing",
            Section::Store => "store",
            Section::Data => "data",
            Section::State => "state",
            Section::Derived => "derived",
            Section::Effects => "effects",
            Section::Handlers => "handlers",
            Section::Render => "render",
        }
    }
}

/// When a hook's function arguments run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callbacks {
    /// Called during render (`useMemo`, lazy `useState` initialiser, unknown calls).
    Eager,
    /// Called later (effects, `useCallback`): references inside create no ordering edge.
    Lazy,
}

/// What Curator knows about a hook call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookInfo {
    pub section: Section,
    pub callbacks: Callbacks,
    /// Registers effects: relative order with other effect registrations is preserved (§7.5).
    pub registers_effects: bool,
    /// May run arbitrary code during render: relative order with other such statements is preserved.
    pub render_side_effects: bool,
    /// Not in any table: section comes from `unknownHooks`.
    pub unknown: bool,
}

const ROUTING: &[&str] = &[
    "useNavigation",
    "useNavigationState",
    "useRoute",
    "useRouter",
    "useParams",
    "useSearchParams",
    "useLocalSearchParams",
    "useGlobalSearchParams",
    "usePathname",
    "useSegments",
    "useIsFocused",
    "useContext",
    "use",
    "useTheme",
    "useTranslation",
    "useIntl",
    "useSafeAreaInsets",
    "useSafeAreaFrame",
    "useWindowDimensions",
    "useColorScheme",
];

const STORE: &[&str] = &[
    "useSelector",
    "useDispatch",
    "useAppSelector",
    "useAppDispatch",
    "useStore",
    "useAtom",
    "useAtomValue",
    "useSetAtom",
    "useRecoilState",
    "useRecoilValue",
    "useSetRecoilState",
    "useRecoilCallback",
    "useLocalObservable",
];

const DATA: &[&str] = &[
    "useQuery",
    "useQueries",
    "useSuspenseQuery",
    "useSuspenseQueries",
    "useInfiniteQuery",
    "useSuspenseInfiniteQuery",
    "useMutation",
    "useQueryClient",
    "useIsFetching",
    "useIsMutating",
    "useSWR",
    "useSWRInfinite",
    "useSWRMutation",
    "useLazyQuery",
    "useSubscription",
    "useApolloClient",
    "useForm",
    "useFormContext",
    "useFieldArray",
    "useWatch",
    "useController",
];

const STATE: &[&str] = &[
    "useState",
    "useReducer",
    "useRef",
    "useId",
    "useTransition",
    "useActionState",
    "useFormState",
    "useOptimistic",
    "useSharedValue",
    "useAnimatedRef",
];

const DERIVED: &[&str] = &[
    "useMemo",
    "useDeferredValue",
    "useSyncExternalStore",
    "useAnimatedStyle",
    "useAnimatedProps",
    "useDerivedValue",
    "useAnimatedScrollHandler",
];

const EFFECTS: &[&str] = &[
    "useEffect",
    "useLayoutEffect",
    "useInsertionEffect",
    "useFocusEffect",
    "useAnimatedReaction",
    "useImperativeHandle",
    "useDebugValue",
];

const HANDLERS: &[&str] = &[
    "useCallback",
    "useEvent",
    "useEffectEvent",
    "useWorkletCallback",
    "useAnimatedGestureHandler",
];

/// Hooks whose function arguments are *not* called during render.
const LAZY_CALLBACKS: &[&str] = &[
    "useEffect",
    "useLayoutEffect",
    "useInsertionEffect",
    "useFocusEffect",
    "useAnimatedReaction",
    "useImperativeHandle",
    "useCallback",
    "useEvent",
    "useEffectEvent",
    "useWorkletCallback",
    "useAnimatedGestureHandler",
    "useAnimatedScrollHandler",
    "useRecoilCallback",
];

/// True for `useX` / `use` names.
/// Built-in hooks of a section (for docs and rules export).
pub fn builtin_hooks(section: Section) -> &'static [&'static str] {
    match section {
        Section::Props => &[],
        Section::Routing => ROUTING,
        Section::Store => STORE,
        Section::Data => DATA,
        Section::State => STATE,
        Section::Derived => DERIVED,
        Section::Effects => EFFECTS,
        Section::Handlers => HANDLERS,
        Section::Render => &[],
    }
}

pub fn is_hook_name(name: &str) -> bool {
    name == "use"
        || name
            .strip_prefix("use")
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// True when the callee's function arguments are not called during render: the known
/// deferred hooks, plus any `use…Callback` hook (`useNonReactiveCallback`, `useDebouncedCallback`).
pub fn has_lazy_callbacks(callee: &str, options: &Options) -> bool {
    LAZY_CALLBACKS.contains(&callee)
        || (is_hook_name(callee) && callee.ends_with("Callback"))
        || options.lazy_callbacks.iter().any(|n| n == callee)
}

/// Section and behaviour of a hook call. `None` when `name` is not a hook.
pub fn hook_info(name: &str, options: &Options) -> Option<HookInfo> {
    if !is_hook_name(name) {
        return None;
    }
    let unknown_hooks = options.unknown_hooks;
    let callbacks = if has_lazy_callbacks(name, options) {
        Callbacks::Lazy
    } else {
        Callbacks::Eager
    };
    let known = |section| {
        Some(HookInfo {
            section,
            callbacks,
            registers_effects: section == Section::Effects,
            render_side_effects: false,
            unknown: false,
        })
    };
    // Team configuration wins over the built-in tables.
    if let Some(section) = options.configured_section(name) {
        return known(section);
    }
    let is = |table: &[&str]| table.contains(&name);
    if is(ROUTING) {
        return known(Section::Routing);
    }
    if is(STORE) || is_store_pattern(name) {
        return known(Section::Store);
    }
    if is(DATA) || is_rtk_query_hook(name) {
        return known(Section::Data);
    }
    if is(STATE) {
        return known(Section::State);
    }
    if is(DERIVED) {
        return known(Section::Derived);
    }
    if is(EFFECTS) {
        return known(Section::Effects);
    }
    if is(HANDLERS) {
        return known(Section::Handlers);
    }
    // Unknown custom hook: may register effects and run code during render.
    // `use…Callback` hooks make handlers.
    Some(HookInfo {
        section: if name.ends_with("Callback") {
            Section::Handlers
        } else {
            unknown_hooks
        },
        callbacks,
        registers_effects: true,
        render_side_effects: true,
        unknown: true,
    })
}

/// Zustand-style `useXStore`, Jotai `useAtomX`.
fn is_store_pattern(name: &str) -> bool {
    (name.ends_with("Store") && name.len() > "useStore".len()) || name.starts_with("useAtom")
}

/// RTK Query generated hooks: `useGetOrdersQuery`, `useLazyGetOrdersQuery`, `useUpdateOrderMutation`.
fn is_rtk_query_hook(name: &str) -> bool {
    let core = name
        .strip_prefix("useLazy")
        .or_else(|| name.strip_prefix("use"))
        .unwrap_or(name);
    !core.is_empty()
        && (name.ends_with("Query") || name.ends_with("Mutation") || name.ends_with("QueryState"))
        && core != "Query"
        && core != "Mutation"
}

/// Calls during render that are known not to have side effects (kept out of the
/// render-side-effect chain).
pub fn is_pure_call(callee: &str) -> bool {
    matches!(
        callee,
        "select"          // Platform.select
            | "create"    // StyleSheet.create
            | "flatten"
            | "compose"
            | "Boolean"
            | "Number"
            | "String"
            | "parseInt"
            | "parseFloat"
            | "isArray"
            | "keys"
            | "values"
            | "entries"
            | "fromEntries"
            | "stringify"
            | "parse"
            | "min"
            | "max"
            | "round"
            | "floor"
            | "ceil"
            | "abs"
            | "map"
            | "filter"
            | "find"
            | "findIndex"
            | "some"
            | "every"
            | "reduce"
            | "includes"
            | "slice"
            | "concat"
            | "join"
            | "split"
            | "trim"
            | "toFixed"
            | "toString"
            | "toUpperCase"
            | "toLowerCase"
            | "t"
            // Reanimated helpers
            | "withTiming"
            | "withSpring"
            | "withDecay"
            | "withDelay"
            | "withSequence"
            | "withRepeat"
            | "interpolate"
            | "interpolateColor"
            | "clsx"
            | "cn"
            | "cva"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_hooks_are_known() {
        let mut o: Options = serde_json::from_str(
            r#"{ "sections": { "handlers": { "hooks": ["usePreventDoubleTap"] }, "effects": { "match": "^useOn[A-Z]" } },
                 "lazyCallbacks": ["useStableHandler"] }"#,
        )
        .unwrap();
        o.prepare().unwrap();
        let h = hook_info("usePreventDoubleTap", &o).unwrap();
        assert_eq!(h.section, Section::Handlers);
        assert!(!h.unknown && !h.registers_effects && !h.render_side_effects);
        let e = hook_info("useOnAppState", &o).unwrap();
        assert_eq!(e.section, Section::Effects);
        assert!(e.registers_effects);
        assert!(has_lazy_callbacks("useStableHandler", &o));
        // Config also overrides built-in tables.
        let mut moved: Options =
            serde_json::from_str(r#"{ "sections": { "store": { "hooks": ["useContext"] } } }"#).unwrap();
        moved.prepare().unwrap();
        assert_eq!(hook_info("useContext", &moved).unwrap().section, Section::Store);
    }

    #[test]
    fn classifies_default_hooks() {
        let o = Options::default();
        let s = |n| hook_info(n, &o).map(|h| h.section);
        assert_eq!(s("useNavigation"), Some(Section::Routing));
        assert_eq!(s("useSelector"), Some(Section::Store));
        assert_eq!(s("useCartStore"), Some(Section::Store));
        assert_eq!(s("useAtomValue"), Some(Section::Store));
        assert_eq!(s("useQuery"), Some(Section::Data));
        assert_eq!(s("useGetOrdersQuery"), Some(Section::Data));
        assert_eq!(s("useLazyGetOrdersQuery"), Some(Section::Data));
        assert_eq!(s("useState"), Some(Section::State));
        assert_eq!(s("useMemo"), Some(Section::Derived));
        assert_eq!(s("useEffect"), Some(Section::Effects));
        assert_eq!(s("useCallback"), Some(Section::Handlers));
        assert_eq!(s("useOrderTotals"), Some(Section::Routing));
        assert_eq!(s("useDebouncedCallback"), Some(Section::Handlers));
        assert!(has_lazy_callbacks("useNonReactiveCallback", &o));
        assert!(!has_lazy_callbacks("usePreventDoubleTap", &o));
        assert_eq!(s("user"), None);
        assert_eq!(s("format"), None);
    }

    #[test]
    fn unknown_hooks_are_ordered() {
        let o = Options::default();
        let h = hook_info("useOrderTotals", &o).unwrap();
        assert!(h.unknown && h.registers_effects && h.render_side_effects);
        let e = hook_info("useEffect", &o).unwrap();
        assert!(e.registers_effects && !e.render_side_effects);
        assert_eq!(e.callbacks, Callbacks::Lazy);
        assert_eq!(hook_info("useMemo", &o).unwrap().callbacks, Callbacks::Eager);
    }
}
