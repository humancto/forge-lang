/// Forge Abstract Syntax Tree
/// Every valid Forge program is represented as a tree of these nodes.

#[derive(Debug, Clone)]
pub struct SpannedStmt {
    pub stmt: Stmt,
    pub line: usize,
    pub col: usize,
}

impl SpannedStmt {
    pub fn new(stmt: Stmt, line: usize, col: usize) -> Self {
        Self { stmt, line, col }
    }

    /// Create a SpannedStmt with no position info (for generated/test code)
    pub fn unspanned(stmt: Stmt) -> Self {
        Self {
            stmt,
            line: 0,
            col: 0,
        }
    }
}

/// One name of `import { name [as alias] } from "path"`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportName {
    /// The name the module defines.
    pub name: String,
    /// The name it is bound to here, when renamed with `as`.
    pub alias: Option<String>,
}

impl ImportName {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            alias: None,
        }
    }

    /// The name the import binds in the importing scope.
    pub fn binding(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

/// What an `import native` statement binds.
#[derive(Debug, Clone, PartialEq)]
pub enum NativeBinding {
    /// `import native "path" [as name]`: one name bound to an object whose
    /// members are the library's functions.
    Namespace(String),
    /// `import { f, g } from native "path"`: each function bound directly.
    Names(Vec<String>),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Program {
    pub statements: Vec<SpannedStmt>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        type_ann: Option<TypeAnn>,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    FnDef {
        name: String,
        type_params: Vec<String>,
        params: Vec<Param>,
        return_type: Option<TypeAnn>,
        body: Vec<SpannedStmt>,
        decorators: Vec<Decorator>,
        is_async: bool,
        /// `requires` / `ensures` / `uses` clauses (RFC 0009).
        clauses: Clauses,
    },
    /// `let [mut] {a, b: c} = v`, `let [mut] [x, ...rest] = v`,
    /// `let [mut] (a, b) = v`, and the 2026 `unpack ... from v`.
    Destructure {
        pattern: DestructurePattern,
        value: Expr,
        /// `let mut` patterns bind mutable variables (`unpack`: immutable).
        mutable: bool,
    },
    StructDef {
        name: String,
        type_params: Vec<String>,
        fields: Vec<FieldDef>,
    },
    Return(Option<Expr>),
    If {
        condition: Expr,
        then_body: Vec<SpannedStmt>,
        else_body: Option<Vec<SpannedStmt>>,
    },
    Match {
        subject: Expr,
        arms: Vec<MatchArm>,
    },
    For {
        var: String,
        var2: Option<String>,
        iterable: Expr,
        body: Vec<SpannedStmt>,
    },
    While {
        condition: Expr,
        body: Vec<SpannedStmt>,
    },
    Loop {
        body: Vec<SpannedStmt>,
    },
    Break,
    Continue,
    Spawn {
        body: Vec<SpannedStmt>,
    },
    Squad {
        body: Vec<SpannedStmt>,
    },
    DecoratorStmt(Decorator),
    TypeDef {
        name: String,
        variants: Vec<Variant>,
    },
    InterfaceDef {
        name: String,
        methods: Vec<MethodSig>,
    },
    /// impl/give block: attach methods to a type
    ImplBlock {
        type_name: String,
        ability: Option<String>,
        methods: Vec<SpannedStmt>,
    },
    TryCatch {
        try_body: Vec<SpannedStmt>,
        catch_var: String,
        catch_body: Vec<SpannedStmt>,
    },
    /// `import "path"` (every top-level definition) or
    /// `import { a, b as c } from "path"`.
    Import {
        path: String,
        names: Option<Vec<ImportName>>,
    },
    /// `import "path" as name`: bind `name` to the module's namespace, an
    /// object whose members are every name the module's top level binds
    /// (functions, variables, type names, variants, interfaces, structs and
    /// re-exports: `semantics::namespace_members`), plus `__module__` (the
    /// path as written). The module itself runs
    /// once per program, like any other import of it.
    ImportNamespace {
        path: String,
        name: String,
    },
    /// `import native "path" [as name]` / `import { f, g } from native "path"`:
    /// load a native plugin (see `src/plugins`). Bound names are known here,
    /// at parse time; nothing is loaded until the statement runs.
    ImportNative {
        path: String,
        binding: NativeBinding,
    },
    YieldStmt(Expr),
    /// when subject { < val -> expr, else -> expr }
    When {
        subject: Expr,
        arms: Vec<WhenArm>,
    },
    /// check expr is/contains/between validation
    CheckStmt {
        expr: Expr,
        check_kind: CheckKind,
    },
    /// safe { body } -- null-safe execution
    SafeBlock {
        body: Vec<SpannedStmt>,
    },
    /// timeout N seconds { body }
    TimeoutBlock {
        duration: Expr,
        body: Vec<SpannedStmt>,
    },
    /// retry N times { body }
    RetryBlock {
        count: Expr,
        body: Vec<SpannedStmt>,
    },
    /// schedule every N seconds/minutes { body }
    ScheduleBlock {
        interval: Expr,
        unit: String,
        body: Vec<SpannedStmt>,
    },
    /// watch "path" { body }
    WatchBlock {
        path: Expr,
        body: Vec<SpannedStmt>,
    },
    /// prompt name(params) { system/user/returns }
    PromptDef {
        name: String,
        params: Vec<Param>,
        system: String,
        user_template: String,
        returns: Option<String>,
    },
    /// agent name(params) { tools, goal, max_steps }
    AgentDef {
        name: String,
        params: Vec<Param>,
        tools: Vec<String>,
        goal: String,
        max_steps: usize,
    },
    Expression(Expr),
}

#[derive(Debug, Clone)]
pub struct WhenArm {
    pub op: Option<BinOp>,
    pub value: Option<Expr>,
    pub result: Expr,
    pub is_else: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum CheckKind {
    IsNotEmpty,
    Contains(Expr),
    Between(Expr, Expr),
    IsTrue,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Expr {
    Int(i64),
    Float(f64),
    StringLit(String),
    StringInterp(Vec<StringPart>),
    Bool(bool),
    Object(Vec<(String, Expr)>),
    Array(Vec<Expr>),
    Tuple(Vec<Expr>),
    Ident(String),
    BinOp {
        left: Box<Expr>,
        op: BinOp,
        right: Box<Expr>,
    },
    UnaryOp {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    FieldAccess {
        object: Box<Expr>,
        field: String,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        function: Box<Expr>,
        args: Vec<Expr>,
    },
    Try(Box<Expr>),
    Pipeline {
        value: Box<Expr>,
        function: Box<Expr>,
    },
    Lambda {
        params: Vec<Param>,
        body: Vec<SpannedStmt>,
    },
    Await(Box<Expr>),
    Spawn(Vec<SpannedStmt>),
    Squad(Vec<SpannedStmt>),
    Spread(Box<Expr>),
    Must(Box<Expr>),
    Freeze(Box<Expr>),
    Ask(Box<Expr>),
    WhereFilter {
        source: Box<Expr>,
        field: String,
        op: BinOp,
        value: Box<Expr>,
    },
    PipeChain {
        source: Box<Expr>,
        steps: Vec<PipeStep>,
    },
    MethodCall {
        object: Box<Expr>,
        method: String,
        args: Vec<Expr>,
    },
    StructInit {
        name: String,
        fields: Vec<(String, Expr)>,
        /// `m.Point { ... }`: the namespace (`import "..." as m`) the
        /// struct is read from. Both engines check that `m.Point` is the
        /// module's struct `Point` before building the value.
        namespace: Option<String>,
    },
    Block(Vec<SpannedStmt>),
}

#[derive(Debug, Clone)]
pub enum StringPart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOp {
    Neg,
    Not,
}

/// The contract and effect clauses written between a function's signature
/// and its body (RFC 0009):
///
/// ```text
/// fn withdraw(acct, amount) -> Account
///     requires amount > 0
///     ensures result.balance == acct.balance - amount
///     uses none
/// { ... }
/// ```
#[derive(Debug, Clone, Default)]
pub struct Clauses {
    /// Preconditions, in source order.
    pub requires: Vec<Clause>,
    /// Postconditions, in source order (`result` is the returned value,
    /// `old(e)` the value of `e` on entry).
    pub ensures: Vec<Clause>,
    /// The capabilities the function may use; `None` when there is no
    /// `uses` clause (unconstrained), `Some(vec![])` for `uses none`.
    pub uses: Option<Vec<Effect>>,
}

impl Clauses {
    pub fn is_empty(&self) -> bool {
        self.requires.is_empty() && self.ensures.is_empty() && self.uses.is_none()
    }
}

/// One `requires` or `ensures` condition.
#[derive(Debug, Clone)]
pub struct Clause {
    pub expr: Expr,
    /// Line of the clause keyword.
    pub line: usize,
    pub col: usize,
}

/// One entry of a `uses` clause: a capability name with an optional scope,
/// `net("api.example.com")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effect {
    pub name: String,
    pub scope: Option<String>,
}

/// The capability names a `uses` clause may list, and whether each takes a
/// scope argument (a path prefix, host or library, as the matching
/// `--allow-*` flag does).
pub const EFFECT_NAMES: &[(&str, bool)] = &[
    ("read", true),
    ("write", true),
    ("net", true),
    ("env", false),
    ("db", false),
    ("run", false),
    ("ai", false),
    ("process", false),
    ("ffi", true),
];

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Param {
    pub name: String,
    pub type_ann: Option<TypeAnn>,
    pub default: Option<Expr>,
    /// Whether this is a method's receiver (`it`), and whether it is
    /// declared `mut it`.
    pub kind: ParamKind,
}

/// How a parameter binds its argument.
///
/// The first parameter of a method in an `impl`/`give` block, when it is
/// named `it` (or `self`), is the method's *receiver*: the value the method
/// is called on. A plain receiver is immutable inside the method (assigning
/// to it or to one of its fields is E0006 / T0017). A `mut it` receiver may
/// be updated, and when the method returns normally its final value is
/// written back to the place the method was called on (`c.inc()`,
/// `xs[i].inc()`, `o.f.inc()`; see `semantics::temporary_receiver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamKind {
    /// An ordinary (mutable) parameter.
    #[default]
    Plain,
    /// A method's receiver declared `it`: immutable.
    Receiver,
    /// A method's receiver declared `mut it`: mutable, written back.
    MutReceiver,
}

impl Param {
    /// An ordinary parameter.
    pub fn plain(
        name: impl Into<String>,
        type_ann: Option<TypeAnn>,
        default: Option<Expr>,
    ) -> Self {
        Self {
            name: name.into(),
            type_ann,
            default,
            kind: ParamKind::Plain,
        }
    }

    /// Whether the parameter is bound mutably (everything but a plain
    /// receiver).
    pub fn is_mutable(&self) -> bool {
        self.kind != ParamKind::Receiver
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct FieldDef {
    pub name: String,
    pub type_ann: TypeAnn,
    pub default: Option<Expr>,
    pub embedded: bool,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum TypeAnn {
    Simple(String),
    Array(Box<TypeAnn>),
    Generic(String, Vec<TypeAnn>),
    Function(Vec<TypeAnn>, Box<TypeAnn>),
    Optional(Box<TypeAnn>),
    Tuple(Vec<TypeAnn>),
}

#[derive(Debug, Clone)]
pub struct Decorator {
    pub name: String,
    pub args: Vec<DecoratorArg>,
}

#[derive(Debug, Clone)]
pub enum DecoratorArg {
    Positional(Expr),
    Named(String, Expr),
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    /// `pattern if guard => body`: the arm is taken only when the pattern
    /// matches and the guard (evaluated with the pattern's bindings in
    /// scope) is truthy; otherwise matching continues with the next arm.
    pub guard: Option<Expr>,
    pub body: Vec<SpannedStmt>,
}

#[derive(Debug, Clone)]
pub struct Variant {
    pub name: String,
    pub fields: Vec<TypeAnn>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct MethodSig {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<TypeAnn>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum PipeStep {
    Keep(Box<Expr>),
    Sort(Option<String>),
    Take(Box<Expr>),
    Apply(Box<Expr>),
}

#[derive(Debug, Clone)]
pub enum DestructurePattern {
    /// `(field, binding)` pairs: `{a, b: c}` is `[("a", "a"), ("b", "c")]`.
    Object(Vec<(String, String)>),
    Array {
        items: Vec<String>,
        rest: Option<String>,
    },
    Tuple(Vec<String>),
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Literal(Expr),
    Binding(String),
    /// `Name(fields...)`, or `ns.Name(fields...)` with `namespace` set
    /// (after `import "m.fg" as ns`): a namespaced pattern matches only
    /// values built by that namespace's member `Name`
    /// (`semantics::namespaced_variant_matches`).
    Constructor {
        name: String,
        fields: Vec<Pattern>,
        namespace: Option<String>,
    },
    /// `p1 | p2 | ...`: matches when any alternative matches; the first
    /// matching alternative supplies the bindings. The parser requires
    /// every alternative to bind the same names.
    Or(Vec<Pattern>),
}

impl Pattern {
    /// Every name a binding pattern introduces, in order of first
    /// appearance (each name once). Bare names that the engines may treat
    /// as unit variants (`Red`, `None`) are included: whether they bind
    /// is only known at run time.
    pub fn binding_names(&self) -> Vec<&str> {
        fn walk<'a>(p: &'a Pattern, out: &mut Vec<&'a str>) {
            match p {
                Pattern::Wildcard | Pattern::Literal(_) => {}
                Pattern::Binding(name) => {
                    if !out.contains(&name.as_str()) {
                        out.push(name);
                    }
                }
                Pattern::Constructor { fields, .. } => fields.iter().for_each(|f| walk(f, out)),
                Pattern::Or(alts) => alts.iter().for_each(|a| walk(a, out)),
            }
        }
        let mut out = Vec::new();
        walk(self, &mut out);
        out
    }

    /// The alternatives of a top-level or-pattern, or the pattern itself.
    pub fn alternatives(&self) -> &[Pattern] {
        match self {
            Pattern::Or(alts) => alts,
            other => std::slice::from_ref(other),
        }
    }
}

/// Whether a bare name in a pattern reads as a variant (`Red`, `None`)
/// rather than a new binding: it starts with an uppercase letter or is
/// `null`. Used for the or-pattern rule "every alternative binds the same
/// names", which cannot know at parse time which names are variants.
pub fn looks_like_variant(name: &str) -> bool {
    name == "null" || name.chars().next().is_some_and(|c| c.is_uppercase())
}
