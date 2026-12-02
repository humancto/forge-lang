use super::ast::*;
use super::index::{DefKind, IndexBuilder, OccId, Pos, Role, ScopeKind, Span, SyntaxIndex};
use crate::lexer::literal_braces;
/// Forge Parser — Recursive Descent
/// Converts a token stream into an AST.
/// Expression parsing uses Pratt parsing for correct precedence.
use crate::lexer::token::{Spanned, Token};
use crate::lexer::Lexer;

#[path = "removed.rs"]
mod removed;
use super::soft;

pub struct Parser {
    tokens: Vec<Spanned>,
    pos: usize,
    /// Current nesting of recursive productions (see [`MAX_NESTING`]).
    depth: usize,
    /// Present when the caller asked for a [`SyntaxIndex`]
    /// ([`Parser::with_index`]); every recording helper is a no-op otherwise.
    index: Option<IndexBuilder>,
    /// Source text (as chars, matching token offsets), kept for indexing so
    /// names inside string interpolations get exact columns.
    source: Option<Vec<char>>,
    /// Set while parsing the methods of an `impl`/`give` block: function
    /// definitions there are methods of this type, not variables.
    impl_owner: Option<String>,
    /// Set while parsing the second and later alternatives of an
    /// or-pattern: their bindings are recorded in the index as references
    /// to the first alternative's definitions, so a rename edits them all.
    or_alternative: bool,
    /// Edition 2027 or later: report the removed natural-syntax forms
    /// (`parser/removed.rs`). Read once, when the parser is created.
    report_removed: bool,
    /// Whether `requires` / `ensures` / `uses` clauses are accepted. Off by
    /// default until both engines enforce them (RFC 0009): a clause that
    /// parsed but was not checked would be a silent lie, so run paths
    /// refuse it. Tools that only read the syntax turn it on
    /// ([`Parser::accepting_clauses`]).
    accept_clauses: bool,
    /// Set while a clause condition is parsed: `Name {` there starts the
    /// function body, never a struct literal.
    in_clause: bool,
    /// Names bound by `import "path" as name` so far: `name.Point { ... }`
    /// is a struct literal only after such an import (elsewhere
    /// `a.B { x: 1 }` keeps its old meaning).
    namespaces: std::collections::HashSet<String>,
}

/// Deepest nesting of expressions, statements, patterns and type
/// annotations the parser accepts. Untrusted source (e.g. `((((...` from an
/// agent) must produce a parse error, never a native stack overflow that
/// aborts the host; this also bounds the recursion of every later pass.
pub const MAX_NESTING: usize = 1000;

impl Parser {
    pub fn new(tokens: Vec<Spanned>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            index: None,
            source: None,
            impl_owner: None,
            or_alternative: false,
            report_removed: crate::semantics::edition::current()
                >= crate::semantics::edition::Edition::E2027,
            accept_clauses: false,
            in_clause: false,
            namespaces: std::collections::HashSet::new(),
        }
    }

    /// Accept contract and effect clauses on functions (RFC 0009). For
    /// tools that read syntax without running it (the formatter, tests).
    pub fn accepting_clauses(mut self) -> Self {
        self.accept_clauses = true;
        self
    }

    /// A parser that also builds a [`SyntaxIndex`] of every name and scope
    /// (see `parser::index`). `source` must be the text `tokens` were lexed
    /// from. Retrieve the index with [`Parser::take_index`] after parsing.
    pub fn with_index(tokens: Vec<Spanned>, source: &str) -> Self {
        let mut parser = Self::new(tokens);
        parser.index = Some(IndexBuilder::new());
        parser.source = Some(source.chars().collect());
        parser
    }

    /// The index built so far (complete after a successful
    /// [`Parser::parse_program`]). `None` unless built [`Parser::with_index`].
    pub fn take_index(&mut self) -> Option<SyntaxIndex> {
        let end = self.tokens.last().map(|t| Pos::new(t.line, t.col));
        self.index.take().map(|b| b.finish(end.unwrap_or_default()))
    }

    // ========== Syntax index recording ==========
    //
    // All of these are no-ops unless the parser was built `with_index`.

    fn token_span(&self, i: usize) -> Span {
        match self.tokens.get(i) {
            Some(t) => Span::new(
                Pos::new(t.line, t.col),
                Pos::new(t.line, t.col + t.len.max(1)),
            ),
            None => Span::default(),
        }
    }

    /// Span of the token just consumed.
    fn prev_span(&self) -> Span {
        self.token_span(self.pos.saturating_sub(1))
    }

    fn cur_start(&self) -> Pos {
        self.token_span(self.pos).start
    }

    fn prev_end(&self) -> Pos {
        self.prev_span().end
    }

    /// Record the token just consumed as `name` in `role`.
    fn note_prev(&mut self, name: &str, role: Role) -> Option<OccId> {
        let span = self.prev_span();
        self.index.as_mut().map(|ix| ix.reference(name, span, role))
    }

    /// Record the token just consumed as a definition.
    fn note_def(&mut self, name: &str, kind: DefKind) -> Option<OccId> {
        let span = self.prev_span();
        self.index.as_mut().map(|ix| ix.def(name, span, kind))
    }

    fn set_visible(&mut self, occ: Option<OccId>, pos: Pos) {
        if let (Some(ix), Some(occ)) = (self.index.as_mut(), occ) {
            ix.set_visible_from(occ, pos);
        }
    }

    fn hoist(&mut self, occ: Option<OccId>) {
        if let (Some(ix), Some(occ)) = (self.index.as_mut(), occ) {
            ix.hoist_to_scope(occ);
        }
    }

    fn open_scope(&mut self, kind: ScopeKind, start: Pos) {
        if let Some(ix) = self.index.as_mut() {
            ix.open_scope(kind, start);
        }
    }

    fn close_scope(&mut self) {
        let end = self.prev_end();
        if let Some(ix) = self.index.as_mut() {
            ix.close_scope(end);
        }
    }

    /// Run `f` inside a scope opened at `start`; the scope is closed (at the
    /// end of the last consumed token) whether `f` succeeds or not.
    fn scoped<T>(
        &mut self,
        kind: ScopeKind,
        start: Pos,
        f: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        self.open_scope(kind, start);
        let result = f(self);
        self.close_scope();
        result
    }

    /// Enter one level of a recursive production. Pair with
    /// [`Parser::leave`] (see [`Parser::nested`]).
    fn enter(&mut self) -> Result<(), ParseError> {
        if self.depth >= MAX_NESTING || crate::runtime::recursion::native_stack_exhausted() {
            return Err(self.error("code is nested too deeply"));
        }
        self.depth += 1;
        Ok(())
    }

    fn nested<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        self.enter()?;
        let result = f(self);
        self.depth -= 1;
        result
    }

    /// Return (line, col) of the current token position.
    fn current_pos(&self) -> (usize, usize) {
        if self.pos < self.tokens.len() {
            (self.tokens[self.pos].line, self.tokens[self.pos].col)
        } else {
            (0, 0)
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut statements = Vec::new();
        self.skip_newlines();

        while !self.is_at_end() {
            let (line, col) = self.current_pos();
            let stmt = self.parse_statement()?;
            statements.push(SpannedStmt::new(stmt, line, col));
            self.skip_newlines();
        }

        Ok(Program { statements })
    }

    // ========== Statement Parsing ==========

    fn parse_statement(&mut self) -> Result<Stmt, ParseError> {
        self.nested(Self::parse_statement_inner)
    }

    fn parse_statement_inner(&mut self) -> Result<Stmt, ParseError> {
        self.skip_newlines();
        let start = self.cur_start();
        if let Some(ix) = self.index.as_mut() {
            ix.push_stmt(start);
        }
        let result = self.parse_statement_kind();
        if let Some(ix) = self.index.as_mut() {
            ix.pop_stmt();
        }
        result
    }

    /// Parse a statement that is not reached through
    /// [`Parser::parse_statement`] (an `else if`, an `impl` method) so the
    /// index still attributes its names to it.
    fn as_statement(
        &mut self,
        start: Pos,
        f: impl FnOnce(&mut Self) -> Result<Stmt, ParseError>,
    ) -> Result<Stmt, ParseError> {
        if let Some(ix) = self.index.as_mut() {
            ix.push_stmt(start);
        }
        let result = f(self);
        if let Some(ix) = self.index.as_mut() {
            ix.pop_stmt();
        }
        result
    }

    /// At an operand position: a soft keyword used as a name (`order`,
    /// `safe(x)`, `from = 1`) becomes an identifier token (`parser::soft`).
    fn soften_keyword(&mut self, statement: bool) {
        if let Some(word) = soft::soft_word(&self.current_token()) {
            if soft::keyword_is_name(&self.tokens, self.pos, statement) {
                self.tokens[self.pos].token = Token::Ident(word.to_string());
            }
        }
    }

    fn parse_statement_kind(&mut self) -> Result<Stmt, ParseError> {
        self.soften_keyword(true);
        match self.current_token() {
            Token::Let => self.parse_let(),
            // `set` is context-sensitive: `set(...)` is the set() constructor call,
            // while `set name to value` / `set mut name to value` is the natural-language
            // assignment statement. Peek ahead to disambiguate.
            Token::Set if matches!(self.peek_token(1), Token::LParen) => {
                self.parse_expr_or_assign()
            }
            Token::Set => self.parse_set(),
            Token::Change => self.parse_change(),
            Token::Fn | Token::Define => self.parse_fn_def(Vec::new()),
            Token::Type if self.is_type_definition_start() => self.parse_type_def(),
            Token::Interface | Token::Power => self.parse_interface_def(),
            Token::Struct | Token::Thing => self.parse_struct_def(),
            Token::Impl | Token::Give => self.parse_impl_block(),
            Token::Return => self.parse_return(),
            Token::If => self.parse_if(),
            Token::Match => self.parse_match(),
            Token::For => self.parse_for(),
            Token::While => self.parse_while(),
            Token::Loop => self.parse_loop(),
            Token::Repeat => self.parse_repeat(),
            Token::Break => {
                self.advance();
                Ok(Stmt::Break)
            }
            Token::Continue => {
                self.advance();
                Ok(Stmt::Continue)
            }
            Token::Spawn => self.parse_spawn(),
            Token::Squad => self.parse_squad(),
            Token::At => self.parse_decorator_or_fn(),
            Token::Say | Token::Yell | Token::Whisper => self.parse_say_yell_whisper(),
            Token::Grab => self.parse_grab(),
            Token::Wait => self.parse_wait(),
            Token::TryKw => self.parse_try_catch(),
            Token::Import => self.parse_import(),
            Token::Async | Token::ForgeKw => self.parse_fn_def(Vec::new()),
            Token::Yield | Token::Emit => self.parse_yield(),
            Token::Unpack => self.parse_unpack(),
            Token::When => self.parse_when(),
            Token::Check => self.parse_check(),
            Token::Safe => self.parse_safe_block(),
            Token::Timeout => self.parse_timeout(),
            Token::Retry => self.parse_retry(),
            Token::Schedule => self.parse_schedule(),
            Token::Watch => self.parse_watch(),
            Token::Prompt => self.parse_prompt_def(),
            Token::Agent => self.parse_agent_def(),
            Token::Download => self.parse_download(),
            Token::Crawl => self.parse_crawl(),
            // Edition 2027: a removed natural-syntax form (`set x to 1`, ...).
            Token::Ident(_) => match self.removed_statement_form() {
                Some(err) => Err(err),
                None => self.parse_expr_or_assign(),
            },
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_let(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Let)?;

        let mutable = if self.check(&Token::Mut) {
            self.advance();
            true
        } else {
            false
        };

        // Destructuring: let (a, b) = tuple, let {a, b: c} = obj,
        // let [x, ...rest] = arr
        if self.check(&Token::LParen) || self.check(&Token::LBrace) || self.check(&Token::LBracket)
        {
            let mut defs = Vec::new();
            let pattern = self.parse_destructure_pattern(mutable, &mut defs)?;
            self.expect(Token::Eq)?;
            let value = self.parse_expr()?;
            let end = self.prev_end();
            for def in defs {
                self.set_visible(def, end);
            }
            return Ok(Stmt::Destructure {
                pattern,
                value,
                mutable,
            });
        }

        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Variable { mutable });

        let type_ann = if self.check(&Token::Colon) {
            self.advance();
            Some(self.parse_type_ann()?)
        } else {
            None
        };

        self.expect(Token::Eq)?;
        let value = self.parse_expr()?;
        let end = self.prev_end();
        self.set_visible(def, end);

        Ok(Stmt::Let {
            name,
            mutable,
            type_ann,
            value,
        })
    }

    /// Parses: set [mut] name to expr
    fn parse_set(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Set)?;

        let mutable = if self.check(&Token::Mut) {
            self.advance();
            true
        } else {
            false
        };

        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Variable { mutable });
        self.expect(Token::To)?;
        let value = self.parse_expr()?;
        let end = self.prev_end();
        self.set_visible(def, end);

        Ok(Stmt::Let {
            name,
            mutable,
            type_ann: None,
            value,
        })
    }

    /// Parses: change name to expr
    fn parse_change(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Change)?;
        let target = self.parse_expr()?;
        self.expect(Token::To)?;
        let value = self.parse_expr()?;

        Ok(Stmt::Assign { target, value })
    }

    /// Parses: type Name = Variant(fields) | Variant(fields) | ...
    fn parse_type_def(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Type)?;
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::TypeDef);
        self.hoist(def);
        self.expect(Token::Eq)?;
        self.skip_newlines();

        let mut variants = Vec::new();
        loop {
            let variant_name = self.expect_ident_or_type_name()?;
            if matches!(
                self.tokens
                    .get(self.pos.saturating_sub(1))
                    .map(|t| &t.token),
                Some(Token::Ident(_))
            ) {
                let def = self.note_def(
                    &variant_name,
                    DefKind::Variant {
                        owner: name.clone(),
                    },
                );
                self.hoist(def);
            }
            let fields = if self.check(&Token::LParen) {
                self.advance();
                let mut fields = Vec::new();
                while !self.check(&Token::RParen) {
                    fields.push(self.parse_type_ann()?);
                    if self.check(&Token::Comma) {
                        self.advance();
                    }
                }
                self.expect(Token::RParen)?;
                fields
            } else {
                Vec::new()
            };
            variants.push(Variant {
                name: variant_name,
                fields,
            });
            self.skip_newlines();
            // | separates variants -- we use Ident("|") won't work, need to check for Pipe-like token
            // The lexer produces an error for bare `|`, so we check for `||` split or just use Ident
            // Actually the `|` char in `|>` is handled as Pipe. For ADT we need bare `|`.
            // Let's check if next char after skip is an ident (next variant) preceded by nothing,
            // or if there's no more variants
            if self.check_pipe_separator() {
                self.advance(); // skip the `|` separator
                self.skip_newlines();
            } else {
                break;
            }
        }

        Ok(Stmt::TypeDef { name, variants })
    }

    /// Parses: interface Name { fn method(params) -> Type, ... }
    fn parse_interface_def(&mut self) -> Result<Stmt, ParseError> {
        // Accept both: interface Greetable { } / power Greetable { }
        if self.check(&Token::Interface) {
            self.advance();
        } else if self.check(&Token::Power) {
            self.advance();
        } else {
            return Err(self.error("expected 'interface' or 'power'"));
        }
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Interface);
        self.hoist(def);
        self.expect(Token::LBrace)?;
        self.skip_newlines();

        let mut methods = Vec::new();
        while !self.check(&Token::RBrace) {
            if let Some(err) = self.removed_statement_form() {
                return Err(err);
            }
            if self.check(&Token::Fn) || self.check(&Token::Define) {
                self.advance();
            }
            let method_name = self.expect_ident()?;
            self.note_def(
                &method_name,
                DefKind::Method {
                    owner: name.clone(),
                },
            );
            self.expect(Token::LParen)?;
            let start = self.prev_span().start;
            let (params, return_type) = self.scoped(ScopeKind::Signature, start, |p| {
                let params = p.parse_params()?;
                p.expect(Token::RParen)?;
                let return_type = if p.check(&Token::Arrow) {
                    p.advance();
                    Some(p.parse_type_ann()?)
                } else {
                    None
                };
                Ok((params, return_type))
            })?;
            methods.push(MethodSig {
                name: method_name,
                params,
                return_type,
            });
            self.skip_newlines();
        }
        self.expect(Token::RBrace)?;

        Ok(Stmt::InterfaceDef { name, methods })
    }

    /// Parses impl/give blocks:
    ///   Classic: impl Person { fn greet(it) { } }
    ///   Classic: impl Greetable for Person { fn greet(it) { } }
    ///   Natural: give Person { define greet(it) { } }
    ///   Natural: give Person the power Greetable { define greet(it) { } }
    fn parse_impl_block(&mut self) -> Result<Stmt, ParseError> {
        let is_give = self.check(&Token::Give);
        self.advance(); // consume 'impl' or 'give'

        let first_name = self.expect_ident()?;
        self.note_prev(&first_name, Role::TypeRef);
        let mut type_name = first_name.clone();
        let mut ability: Option<String> = None;

        if is_give {
            // Natural: give Person the power Greetable { }
            if self.check(&Token::The) {
                self.advance(); // consume 'the'
                if self.check(&Token::Power) {
                    self.advance(); // consume 'power'
                    let name = self.expect_ident()?;
                    self.note_prev(&name, Role::TypeRef);
                    ability = Some(name);
                } else {
                    return Err(self.error("expected 'power' after 'the'"));
                }
            }
        } else {
            // Classic: impl Greetable for Person { }
            // or:      impl Person { }
            if self.check(&Token::For) {
                // impl Greetable for Person { }
                ability = Some(first_name);
                self.advance(); // consume 'for'
                type_name = self.expect_ident()?;
                self.note_prev(&type_name, Role::TypeRef);
            }
        }

        // Parse method body
        self.expect(Token::LBrace)?;
        self.skip_newlines();

        let mut methods = Vec::new();
        let parsed = self.parse_impl_methods(&type_name, &mut methods);
        self.impl_owner = None;
        parsed?;
        self.expect(Token::RBrace)?;

        Ok(Stmt::ImplBlock {
            type_name,
            ability,
            methods,
        })
    }

    fn parse_impl_methods(
        &mut self,
        type_name: &str,
        methods: &mut Vec<SpannedStmt>,
    ) -> Result<(), ParseError> {
        while !self.check(&Token::RBrace) {
            if let Some(err) = self.removed_statement_form() {
                return Err(err);
            }
            let (line, col) = self.current_pos();
            // `parse_fn_def` takes this, so functions nested in a method
            // body are ordinary functions again.
            self.impl_owner = Some(type_name.to_string());
            let stmt = self.as_statement(Pos::new(line, col), |p| p.parse_fn_def(Vec::new()))?;
            methods.push(SpannedStmt::new(stmt, line, col));
            self.skip_newlines();
        }
        Ok(())
    }

    /// Parses: say/yell/whisper expr
    fn parse_say_yell_whisper(&mut self) -> Result<Stmt, ParseError> {
        let builtin_name = match self.current_token() {
            Token::Say => "say",
            Token::Yell => "yell",
            Token::Whisper => "whisper",
            _ => unreachable!(),
        };
        self.advance();
        let arg = self.parse_expr()?;

        Ok(Stmt::Expression(Expr::Call {
            function: Box::new(Expr::Ident(builtin_name.to_string())),
            args: vec![arg],
        }))
    }

    /// Parses: grab name from expr [with expr]
    fn parse_grab(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Grab)?;
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Variable { mutable: false });
        self.expect(Token::From)?;
        let url_expr = self.parse_expr()?;

        let fetch_call = if self.check(&Token::Ident(String::new())) {
            if let Token::Ident(ref kw) = self.current_token() {
                if kw == "with" {
                    self.advance();
                    let opts = self.parse_expr()?;
                    Expr::Call {
                        function: Box::new(Expr::Ident("fetch".to_string())),
                        args: vec![url_expr, opts],
                    }
                } else {
                    Expr::Call {
                        function: Box::new(Expr::Ident("fetch".to_string())),
                        args: vec![url_expr],
                    }
                }
            } else {
                Expr::Call {
                    function: Box::new(Expr::Ident("fetch".to_string())),
                    args: vec![url_expr],
                }
            }
        } else {
            Expr::Call {
                function: Box::new(Expr::Ident("fetch".to_string())),
                args: vec![url_expr],
            }
        };

        let end = self.prev_end();
        self.set_visible(def, end);
        Ok(Stmt::Let {
            name,
            mutable: false,
            type_ann: None,
            value: fetch_call,
        })
    }

    /// Parses: wait expr [unit]
    fn parse_wait(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Wait)?;
        let duration = self.parse_expr()?;
        let duration = self.parse_duration_in_seconds(duration);

        Ok(Stmt::Expression(Expr::Call {
            function: Box::new(Expr::Ident("wait".to_string())),
            args: vec![duration],
        }))
    }

    /// The duration unit after the number of `wait`, `timeout` or `schedule
    /// every`, on the same line, if there is one: `seconds` (a keyword) or
    /// one of the words of `semantics::DURATION_UNITS` (`ms`, `minute`, ...,
    /// plain names everywhere else). Returns the canonical unit name.
    fn parse_duration_unit(&mut self) -> Option<&'static str> {
        let unit = match self.current_token() {
            Token::Seconds => Some("seconds"),
            Token::Ident(ref w) => crate::semantics::duration_unit(w),
            _ => None,
        };
        if unit.is_some() {
            self.advance();
        }
        unit
    }

    /// `duration` followed by an optional unit, as a number of seconds:
    /// `500 ms` is `500 / 1000.0`, `2 minutes` is `2 * 60` (a fraction stays
    /// exact: `0.5 seconds` is `0.5`).
    fn parse_duration_in_seconds(&mut self, duration: Expr) -> Expr {
        let (op, factor) = match self.parse_duration_unit() {
            None | Some("seconds") => return duration,
            Some("milliseconds") => (BinOp::Div, Expr::Float(1000.0)),
            Some(unit) => (
                BinOp::Mul,
                Expr::Int(crate::semantics::duration_unit_seconds(unit) as i64),
            ),
        };
        Expr::BinOp {
            left: Box::new(duration),
            op,
            right: Box::new(factor),
        }
    }

    /// Parses: try { body } catch name { handler }
    fn parse_try_catch(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::TryKw)?;
        let try_body = self.parse_block()?;
        self.skip_newlines();
        self.expect(Token::Catch)?;
        let start = self.cur_start();
        let (catch_var, catch_body) = self.scoped(ScopeKind::Catch, start, |p| {
            let catch_var = p.expect_ident()?;
            let def = p.note_def(&catch_var, DefKind::CatchVariable);
            p.hoist(def);
            let catch_body = p.parse_block()?;
            Ok((catch_var, catch_body))
        })?;
        Ok(Stmt::TryCatch {
            try_body,
            catch_var,
            catch_body,
        })
    }

    /// Whether the cursor is at the contextual `native "<path>"` of a native
    /// import (`native` is not a keyword, so `import native` alone still
    /// names a module).
    fn at_native_path(&self) -> bool {
        matches!(self.current_token(), Token::Ident(ref s) if s == "native")
            && matches!(self.peek_token(1), Token::StringLit(_))
    }

    /// Parses the string path after `native` in a native import.
    fn parse_native_path(&mut self) -> Result<String, ParseError> {
        self.advance(); // contextual `native`
        match self.current_token() {
            Token::StringLit(s) => {
                self.advance();
                Ok(literal_braces(&s).into_owned())
            }
            _ => Err(self.error("expected a library path string after 'native'")),
        }
    }

    /// Parses: import "path" / import { name, name } from "path"
    /// and the native forms: import native "path" [as name] /
    /// import { name, name } from native "path"
    fn parse_import(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Import)?;

        if self.at_native_path() {
            let path = self.parse_native_path()?;
            // The name is bound at the alias, or (derived from the path) at
            // the path string.
            let mut name_span = self.prev_span();
            let alias = if matches!(self.current_token(), Token::Ident(ref s) if s == "as") {
                self.advance();
                let alias = self.expect_ident()?;
                name_span = self.prev_span();
                Some(alias)
            } else {
                None
            };
            let name = match alias.or_else(|| crate::plugins::default_namespace(&path)) {
                Some(name) => name,
                None => {
                    return Err(self.error(&format!(
                        "cannot derive a name from native library \"{}\"; write: import native \"{}\" as name",
                        path, path
                    )))
                }
            };
            let end = self.prev_end();
            if let Some(ix) = self.index.as_mut() {
                let def = ix.def(
                    &name,
                    name_span,
                    DefKind::NativeImport { path: path.clone() },
                );
                ix.set_visible_from(def, end);
            }
            return Ok(Stmt::ImportNative {
                path,
                binding: NativeBinding::Namespace(name),
            });
        }

        if self.check(&Token::LBrace) {
            // import { name1, name2 as alias } from "path"
            self.advance();
            let mut names: Vec<ImportName> = Vec::new();
            // (span of the name, span of its alias)
            let mut spans: Vec<(Span, Option<Span>)> = Vec::new();
            while !self.check(&Token::RBrace) {
                let mut name = ImportName::new(self.expect_ident()?);
                let name_span = self.prev_span();
                let mut alias_span = None;
                if matches!(self.current_token(), Token::Ident(ref s) if s == "as") {
                    self.advance();
                    name.alias = Some(self.expect_ident()?);
                    alias_span = Some(self.prev_span());
                }
                names.push(name);
                spans.push((name_span, alias_span));
                if self.check(&Token::Comma) {
                    self.advance();
                }
            }
            self.expect(Token::RBrace)?;
            self.expect(Token::From)?;
            if self.at_native_path() {
                if let Some(renamed) = names.iter().find(|n| n.alias.is_some()) {
                    return Err(self.error(&format!(
                        "`as` is not supported in a native import ('{}'); import the library as a namespace instead: import native \"...\" as name",
                        renamed.name
                    )));
                }
                let names: Vec<String> = names.into_iter().map(|n| n.name).collect();
                let path = self.parse_native_path()?;
                let end = self.prev_end();
                if let Some(ix) = self.index.as_mut() {
                    for (name, (span, _)) in names.iter().zip(&spans) {
                        let def = ix.def(name, *span, DefKind::NativeImport { path: path.clone() });
                        ix.set_visible_from(def, end);
                    }
                }
                return Ok(Stmt::ImportNative {
                    path,
                    binding: NativeBinding::Names(names),
                });
            }
            let path = match self.current_token() {
                Token::StringLit(s) => {
                    self.advance();
                    literal_braces(&s).into_owned()
                }
                _ => return Err(self.error("expected string path after 'from'")),
            };
            let end = self.prev_end();
            if let Some(ix) = self.index.as_mut() {
                for (name, (span, alias_span)) in names.iter().zip(spans) {
                    let kind = DefKind::Import {
                        path: path.clone(),
                        name: name.name.clone(),
                    };
                    // A renamed import binds the alias; the module's own
                    // name is a member reference (like `module.name`), so
                    // renaming the definition in the module renames it.
                    let def = match alias_span {
                        Some(alias_span) => {
                            ix.reference(&name.name, span, Role::Field);
                            ix.def(name.binding(), alias_span, kind)
                        }
                        None => ix.def(&name.name, span, kind),
                    };
                    ix.set_visible_from(def, end);
                }
            }
            Ok(Stmt::Import {
                path,
                names: Some(names),
            })
        } else {
            // import "path" or import name
            let path = match self.current_token() {
                Token::StringLit(s) => {
                    self.advance();
                    literal_braces(&s).into_owned()
                }
                Token::Ident(s) => {
                    self.advance();
                    s
                }
                _ => {
                    return Err(self.error(
                        "expected module name or string path after 'import'. Examples: import \"utils.fg\" or import math",
                    ));
                }
            };
            // import "path" as name
            if matches!(self.current_token(), Token::Ident(ref s) if s == "as") {
                self.advance();
                let name = self.expect_ident()?;
                let name_span = self.prev_span();
                let end = self.prev_end();
                if let Some(ix) = self.index.as_mut() {
                    let def = ix.def(&name, name_span, DefKind::Namespace { path: path.clone() });
                    ix.set_visible_from(def, end);
                }
                self.namespaces.insert(name.clone());
                return Ok(Stmt::ImportNamespace { path, name });
            }
            Ok(Stmt::Import { path, names: None })
        }
    }

    fn parse_yield(&mut self) -> Result<Stmt, ParseError> {
        self.advance(); // skip yield or emit
        let expr = self.parse_expr()?;
        Ok(Stmt::YieldStmt(expr))
    }

    /// An identifier bound by destructuring.
    fn expect_bound_ident(
        &mut self,
        mutable: bool,
        defs: &mut Vec<Option<OccId>>,
    ) -> Result<String, ParseError> {
        let name = self.expect_ident()?;
        defs.push(self.note_def(&name, DefKind::Variable { mutable }));
        Ok(name)
    }

    /// A destructuring pattern at the cursor: `{a, b: c}`, `[x, ...rest]`
    /// or `(a, b)` (shared by `let` and `unpack`). The bound names are
    /// recorded in `defs`; the caller makes them visible after the value.
    fn parse_destructure_pattern(
        &mut self,
        mutable: bool,
        defs: &mut Vec<Option<OccId>>,
    ) -> Result<DestructurePattern, ParseError> {
        if self.check(&Token::LBrace) {
            self.advance();
            self.skip_newlines();
            let mut fields = Vec::new();
            while !self.check(&Token::RBrace) {
                // `field` binds `field`; `field: name` binds `name`.
                let field = self.expect_ident()?;
                let binding = if self.check(&Token::Colon) {
                    self.note_prev(&field, Role::Field);
                    self.advance();
                    self.expect_bound_ident(mutable, defs)?
                } else {
                    defs.push(self.note_def(&field, DefKind::Variable { mutable }));
                    field.clone()
                };
                fields.push((field, binding));
                self.skip_newlines();
                if self.check(&Token::Comma) {
                    self.advance();
                }
                self.skip_newlines();
            }
            self.expect(Token::RBrace)?;
            Ok(DestructurePattern::Object(fields))
        } else if self.check(&Token::LBracket) {
            self.advance();
            self.skip_newlines();
            let mut items = Vec::new();
            let mut rest = None;
            while !self.check(&Token::RBracket) {
                if rest.is_some() {
                    return Err(self.error("`...rest` must be the last element of the pattern"));
                }
                if self.check(&Token::DotDotDot) {
                    self.advance();
                    rest = Some(self.expect_bound_ident(mutable, defs)?);
                } else {
                    items.push(self.expect_bound_ident(mutable, defs)?);
                }
                self.skip_newlines();
                if self.check(&Token::Comma) {
                    self.advance();
                }
                self.skip_newlines();
            }
            self.expect(Token::RBracket)?;
            Ok(DestructurePattern::Array { items, rest })
        } else if self.check(&Token::LParen) {
            self.advance();
            let mut names = Vec::new();
            while !self.check(&Token::RParen) {
                names.push(self.expect_bound_ident(mutable, defs)?);
                if self.check(&Token::Comma) {
                    self.advance();
                }
            }
            self.expect(Token::RParen)?;
            Ok(DestructurePattern::Tuple(names))
        } else {
            Err(self.error("expected {, [, or ( to start a destructuring pattern"))
        }
    }

    /// Parses (edition 2026): unpack { a, b } from expr  /  unpack [ a, ...rest ] from expr
    fn parse_unpack(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Unpack)?;
        let mut defs = Vec::new();
        if !(self.check(&Token::LBrace)
            || self.check(&Token::LBracket)
            || self.check(&Token::LParen))
        {
            return Err(self.error("expected {, [, or ( after 'unpack'"));
        }
        let pattern = self.parse_destructure_pattern(false, &mut defs)?;
        self.expect(Token::From)?;
        let value = self.parse_expr()?;
        let end = self.prev_end();
        for def in defs {
            self.set_visible(def, end);
        }

        Ok(Stmt::Destructure {
            pattern,
            value,
            mutable: false,
        })
    }

    fn parse_when(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::When)?;
        let subject = self.parse_expr()?;
        self.expect(Token::LBrace)?;
        self.skip_newlines();
        let mut arms = Vec::new();
        while !self.check(&Token::RBrace) {
            if let Some(err) = self.removed_else_arm() {
                return Err(err);
            }
            if self.check(&Token::Else)
                || ((self.check(&Token::Otherwise) || self.check(&Token::Nah))
                    && matches!(self.peek_token(1), Token::Arrow | Token::FatArrow))
            {
                self.advance();
                if self.check(&Token::Arrow) || self.check(&Token::FatArrow) {
                    self.advance();
                }
                let result = self.parse_expr()?;
                arms.push(WhenArm {
                    op: None,
                    value: None,
                    result,
                    is_else: true,
                });
            } else {
                let op = match self.current_token() {
                    Token::Lt => {
                        self.advance();
                        Some(BinOp::Lt)
                    }
                    Token::Gt => {
                        self.advance();
                        Some(BinOp::Gt)
                    }
                    Token::LtEq => {
                        self.advance();
                        Some(BinOp::LtEq)
                    }
                    Token::GtEq => {
                        self.advance();
                        Some(BinOp::GtEq)
                    }
                    Token::EqEq => {
                        self.advance();
                        Some(BinOp::Eq)
                    }
                    Token::NotEq => {
                        self.advance();
                        Some(BinOp::NotEq)
                    }
                    _ => None,
                };
                let value = Some(self.parse_expr()?);
                if self.check(&Token::Arrow) || self.check(&Token::FatArrow) {
                    self.advance();
                }
                let result = self.parse_expr()?;
                arms.push(WhenArm {
                    op,
                    value,
                    result,
                    is_else: false,
                });
            }
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }
        self.expect(Token::RBrace)?;
        Ok(Stmt::When { subject, arms })
    }

    fn parse_check(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Check)?;
        let expr = self.parse_expr()?;
        let check_kind = if self.check(&Token::Ident(String::new())) {
            match self.current_token() {
                Token::Ident(ref s) if s == "is" => {
                    self.advance();
                    if self.check(&Token::Not) {
                        self.advance();
                    } else if matches!(self.current_token(), Token::Ident(ref s) if s == "not") {
                        self.advance();
                    }
                    if let Token::Ident(ref w) = self.current_token() {
                        if w == "empty" {
                            self.advance();
                            CheckKind::IsNotEmpty
                        } else {
                            CheckKind::IsTrue
                        }
                    } else {
                        CheckKind::IsTrue
                    }
                }
                Token::Ident(ref s) if s == "between" => {
                    self.advance();
                    // Bounds are parsed below the logical operators so the
                    // separator `and` (or `&&`) is never folded into the
                    // lower bound: `check x between 1 && 10` has bounds
                    // 1 and 10, not `1 && 10`.
                    let lo = self.parse_addition()?;
                    match self.current_token() {
                        Token::Ident(ref w) if w == "and" => self.advance(),
                        Token::And => self.advance(),
                        other => {
                            return Err(self.error(&format!(
                            "expected 'and' between the bounds of `check ... between`, found {:?}",
                            other
                        )))
                        }
                    }
                    let hi = self.parse_addition()?;
                    CheckKind::Between(lo, hi)
                }
                _ => CheckKind::IsTrue,
            }
        } else if self.check(&Token::Ident(String::new())) {
            CheckKind::IsTrue
        } else {
            CheckKind::IsTrue
        };
        Ok(Stmt::CheckStmt { expr, check_kind })
    }

    fn parse_safe_block(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Safe)?;
        let body = self.parse_block()?;
        Ok(Stmt::SafeBlock { body })
    }

    fn parse_timeout(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Timeout)?;
        let duration = self.parse_expr()?;
        let duration = self.parse_duration_in_seconds(duration);
        let body = self.parse_block()?;
        Ok(Stmt::TimeoutBlock { duration, body })
    }

    fn parse_retry(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Retry)?;
        let count = self.parse_expr()?;
        if self.check(&Token::Times) {
            self.advance();
        }
        let body = self.parse_block()?;
        Ok(Stmt::RetryBlock { count, body })
    }

    fn parse_schedule(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Schedule)?;
        if self.check(&Token::Every) {
            self.advance();
        }
        let interval = self.parse_expr()?;
        let unit = self.parse_duration_unit().unwrap_or("seconds").to_string();
        let body = self.parse_block()?;
        Ok(Stmt::ScheduleBlock {
            interval,
            unit,
            body,
        })
    }

    fn parse_watch(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Watch)?;
        let path = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::WatchBlock { path, body })
    }

    /// Parses: download url to filepath
    fn parse_download(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Download)?;
        let url = self.parse_expr()?;
        let dest = if self.check(&Token::To) {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };
        // Desugar to: let _dl = http.download(url, dest)
        let mut call_args = vec![url];
        if let Some(d) = dest {
            call_args.push(d);
        }
        Ok(Stmt::Expression(Expr::Call {
            function: Box::new(Expr::FieldAccess {
                object: Box::new(Expr::Ident("http".to_string())),
                field: "download".to_string(),
            }),
            args: call_args,
        }))
    }

    /// Parses: crawl url -> let result = http.crawl(url)
    fn parse_crawl(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Crawl)?;
        let url = self.parse_expr()?;
        Ok(Stmt::Expression(Expr::Call {
            function: Box::new(Expr::FieldAccess {
                object: Box::new(Expr::Ident("http".to_string())),
                field: "crawl".to_string(),
            }),
            args: vec![url],
        }))
    }

    fn parse_prompt_def(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Prompt)?;
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Callable);
        self.expect(Token::LParen)?;
        let start = self.prev_span().start;
        let params = self.scoped(ScopeKind::Function, start, |p| p.parse_params())?;
        self.expect(Token::RParen)?;
        let end = self.prev_end();
        self.set_visible(def, end);
        self.expect(Token::LBrace)?;
        self.skip_newlines();
        let mut system = String::new();
        let mut user_template = String::new();
        let mut returns = None;
        while !self.check(&Token::RBrace) {
            // Every iteration must consume tokens or fail: anything but
            // `name: "string"` used to spin here forever.
            let Token::Ident(key) = self.current_token().clone() else {
                return Err(self.error("expected prompt field (system, user or returns)"));
            };
            self.advance();
            self.expect(Token::Colon)?;
            let (Token::StringLit(val) | Token::RawStringLit(val)) = self.current_token().clone()
            else {
                return Err(self.error("prompt fields must be string literals"));
            };
            let val = literal_braces(&val).into_owned();
            self.advance();
            match key.as_str() {
                "system" => system = val,
                "user" => user_template = val,
                "returns" => returns = Some(val),
                _ => {}
            }
            self.skip_newlines();
        }
        self.expect(Token::RBrace)?;
        Ok(Stmt::PromptDef {
            name,
            params,
            system,
            user_template,
            returns,
        })
    }

    fn parse_agent_def(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Agent)?;
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Callable);
        self.expect(Token::LParen)?;
        let start = self.prev_span().start;
        let params = self.scoped(ScopeKind::Function, start, |p| p.parse_params())?;
        self.expect(Token::RParen)?;
        let end = self.prev_end();
        self.set_visible(def, end);
        self.expect(Token::LBrace)?;
        self.skip_newlines();

        let mut tools = Vec::new();
        let mut goal = String::new();
        let mut max_steps = 5usize;

        while !self.check(&Token::RBrace) {
            let Token::Ident(key) = self.current_token().clone() else {
                return Err(self.error("expected agent field name"));
            };
            self.advance();
            self.expect(Token::Colon)?;

            match key.as_str() {
                "tools" => {
                    self.expect(Token::LBracket)?;
                    self.skip_newlines();
                    while !self.check(&Token::RBracket) {
                        match self.current_token().clone() {
                            Token::StringLit(tool) | Token::RawStringLit(tool) => {
                                tools.push(literal_braces(&tool).into_owned());
                                self.advance();
                            }
                            _ => return Err(self.error("agent tools must be string literals")),
                        }
                        if self.check(&Token::Comma) {
                            self.advance();
                        }
                        self.skip_newlines();
                    }
                    self.expect(Token::RBracket)?;
                }
                "goal" => match self.current_token().clone() {
                    Token::StringLit(text) | Token::RawStringLit(text) => {
                        goal = literal_braces(&text).into_owned();
                        self.advance();
                    }
                    _ => return Err(self.error("agent goal must be a string literal")),
                },
                "max_steps" => match self.current_token().clone() {
                    Token::Int(steps) if steps >= 0 => {
                        max_steps = steps as usize;
                        self.advance();
                    }
                    _ => return Err(self.error("agent max_steps must be a non-negative integer")),
                },
                _ => return Err(self.error("unknown field in agent definition")),
            }

            self.skip_newlines();
        }

        self.expect(Token::RBrace)?;
        Ok(Stmt::AgentDef {
            name,
            params,
            tools,
            goal,
            max_steps,
        })
    }

    /// Parses: repeat expr times { body }
    fn parse_repeat(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Repeat)?;
        let count = self.parse_expr()?;
        if self.check(&Token::Times) {
            self.advance();
        }
        let body = self.parse_block()?;

        Ok(Stmt::For {
            var: "_".to_string(),
            var2: None,
            iterable: Expr::Call {
                function: Box::new(Expr::Ident("range".to_string())),
                args: vec![count],
            },
            body,
        })
    }

    fn parse_type_params(&mut self) -> Result<Vec<String>, ParseError> {
        if !self.check(&Token::Lt) {
            return Ok(vec![]);
        }
        self.advance(); // consume <
        let mut params = Vec::new();
        loop {
            let name = self.expect_ident()?;
            let def = self.note_def(&name, DefKind::TypeParameter);
            self.hoist(def);
            params.push(name);
            if self.check(&Token::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(Token::Gt)?;
        Ok(params)
    }

    fn parse_fn_def(&mut self, decorators: Vec<Decorator>) -> Result<Stmt, ParseError> {
        let is_async = if self.check(&Token::Async) || self.check(&Token::ForgeKw) {
            self.advance();
            true
        } else {
            false
        };

        // After forge/async, fn/define is optional
        if self.check(&Token::Define) {
            self.advance();
        } else if self.check(&Token::Fn) {
            self.advance();
        } else if !is_async {
            return Err(self.error("expected 'fn' or 'define'"));
        }
        let name = self.expect_ident()?;
        let in_method = self.impl_owner.is_some();
        let def = match self.impl_owner.take() {
            Some(owner) => self.note_def(&name, DefKind::Method { owner }),
            None => self.note_def(&name, DefKind::Function),
        };
        let start = self.prev_end();
        let parsed = self.scoped(ScopeKind::Function, start, |p| {
            let type_params = p.parse_type_params()?;

            p.expect(Token::LParen)?;
            let params = p.parse_params_in(in_method)?;
            p.expect(Token::RParen)?;

            let return_type = if p.check(&Token::Arrow) {
                p.advance();
                Some(p.parse_type_ann()?)
            } else {
                None
            };

            let clauses = p.parse_clauses()?;
            let body = p.parse_block()?;
            Ok((type_params, params, return_type, clauses, body))
        });
        let (type_params, params, return_type, clauses, body) = parsed?;
        let end = self.prev_end();
        self.set_visible(def, end);

        Ok(Stmt::FnDef {
            name,
            type_params,
            params,
            return_type,
            body,
            decorators,
            is_async,
            clauses,
        })
    }

    /// The `requires` / `ensures` / `uses` clauses between a function's
    /// signature and its body (RFC 0009), in any order. The three words
    /// are names everywhere else: only an identifier in this position,
    /// which was a syntax error before, starts a clause.
    fn parse_clauses(&mut self) -> Result<Clauses, ParseError> {
        let mut clauses = Clauses::default();
        loop {
            // Clauses usually sit on their own lines; only look past the
            // line break when a clause keyword follows it.
            let mut ahead = self.pos;
            while matches!(
                self.tokens.get(ahead).map(|t| &t.token),
                Some(Token::Newline)
            ) {
                ahead += 1;
            }
            let word = match self.tokens.get(ahead).map(|t| &t.token) {
                Some(Token::Ident(w)) if matches!(w.as_str(), "requires" | "ensures" | "uses") => {
                    w.clone()
                }
                _ => return Ok(clauses),
            };
            self.pos = ahead;
            let (line, col) = self.current_pos();
            if !self.accept_clauses {
                return Err(self.error(&crate::semantics::contracts::not_enforced_yet(&word)));
            }
            self.advance();
            if word == "uses" {
                if clauses.uses.is_some() {
                    return Err(self.error("a function has at most one `uses` clause"));
                }
                clauses.uses = Some(self.parse_effects()?);
                continue;
            }
            let was = std::mem::replace(&mut self.in_clause, true);
            let expr = self.parse_expr();
            self.in_clause = was;
            let clause = Clause {
                expr: expr?,
                line,
                col,
            };
            if word == "requires" {
                clauses.requires.push(clause);
            } else {
                clauses.ensures.push(clause);
            }
        }
    }

    /// The effect list of a `uses` clause: `none`, or capability names
    /// with an optional string scope, separated by commas.
    fn parse_effects(&mut self) -> Result<Vec<Effect>, ParseError> {
        let mut effects: Vec<Effect> = Vec::new();
        loop {
            let name = match self.current_token() {
                Token::Ident(name) => name.clone(),
                _ => return Err(self.error(&crate::semantics::contracts::expected_effect())),
            };
            if name == "none" {
                if !effects.is_empty() {
                    return Err(self.error("`uses none` cannot list other effects"));
                }
                self.advance();
                if self.check(&Token::Comma) {
                    return Err(self.error("`uses none` cannot list other effects"));
                }
                return Ok(effects);
            }
            let Some((_, takes_scope)) = EFFECT_NAMES.iter().find(|(n, _)| *n == name) else {
                return Err(self.error(&crate::semantics::contracts::unknown_effect(&name)));
            };
            self.advance();
            let scope = if self.check(&Token::LParen) {
                if !takes_scope {
                    return Err(self.error(&format!("effect `{}` takes no scope argument", name)));
                }
                self.advance();
                let scope = match self.current_token() {
                    Token::StringLit(text) => crate::lexer::literal_braces(&text).into_owned(),
                    _ => {
                        return Err(self.error(&format!(
                            "the scope of effect `{}` must be a string literal, e.g. {}(\"...\")",
                            name, name
                        )))
                    }
                };
                self.advance();
                self.expect(Token::RParen)?;
                Some(scope)
            } else {
                None
            };
            let effect = Effect { name, scope };
            if effects.contains(&effect) {
                return Err(self.error("the same effect is listed twice"));
            }
            effects.push(effect);
            if self.check(&Token::Comma) {
                self.advance();
            } else {
                return Ok(effects);
            }
        }
    }

    fn parse_struct_def(&mut self) -> Result<Stmt, ParseError> {
        // Accept both: struct Person { } / thing Person { }
        if self.check(&Token::Struct) {
            self.advance();
        } else if self.check(&Token::Thing) {
            self.advance();
        } else {
            return Err(self.error("expected 'struct' or 'thing'"));
        }
        let name = self.expect_ident()?;
        let def = self.note_def(&name, DefKind::Struct);
        self.hoist(def);
        let start = self.prev_end();
        let (type_params, fields) =
            self.scoped(ScopeKind::Struct, start, |p| p.parse_struct_body(&name))?;
        Ok(Stmt::StructDef {
            name,
            type_params,
            fields,
        })
    }

    /// `<T, ...> { field: Type [= default], has embedded: Type, ... }`
    fn parse_struct_body(
        &mut self,
        name: &str,
    ) -> Result<(Vec<String>, Vec<FieldDef>), ParseError> {
        let type_params = self.parse_type_params()?;

        self.expect(Token::LBrace)?;
        self.skip_newlines();

        let mut fields = Vec::new();
        while !self.check(&Token::RBrace) {
            // Contextual "has" — embedding: has address: Address
            let embedded = if let Token::Ident(ref id) = self.current_token() {
                if id == "has" {
                    self.advance();
                    true
                } else {
                    false
                }
            } else {
                false
            };

            let field_name = self.expect_ident()?;
            self.note_def(
                &field_name,
                DefKind::Field {
                    owner: name.to_string(),
                },
            );
            self.expect(Token::Colon)?;
            let type_ann = self.parse_type_ann()?;

            // Optional default: field: Type = expr
            let default = if self.check(&Token::Eq) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };

            fields.push(FieldDef {
                name: field_name,
                type_ann,
                default,
                embedded,
            });
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }

        self.expect(Token::RBrace)?;
        Ok((type_params, fields))
    }

    fn parse_return(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Return)?;

        // Check if there's an expression after return
        if self.is_at_end() || self.check(&Token::RBrace) || self.check(&Token::Newline) {
            return Ok(Stmt::Return(None));
        }

        let expr = self.parse_expr()?;
        Ok(Stmt::Return(Some(expr)))
    }

    fn check_else_keyword(&self) -> bool {
        // `otherwise`/`nah` are soft: only `else` aliases before `{` / `if`.
        self.check(&Token::Else)
            || ((self.check(&Token::Otherwise) || self.check(&Token::Nah))
                && matches!(self.peek_token(1), Token::LBrace | Token::If))
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::If)?;
        let condition = self.parse_expr()?;
        let then_body = self.parse_block()?;

        self.skip_newlines();
        let else_body = if self.check_else_keyword() {
            self.advance();
            if self.check(&Token::If) {
                let (line, col) = if self.pos < self.tokens.len() {
                    (self.tokens[self.pos].line, self.tokens[self.pos].col)
                } else {
                    (0, 0)
                };
                let elif = self.as_statement(Pos::new(line, col), Self::parse_if)?;
                Some(vec![SpannedStmt::new(elif, line, col)])
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };

        Ok(Stmt::If {
            condition,
            then_body,
            else_body,
        })
    }

    fn parse_match(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Match)?;
        let subject = self.parse_expr()?;

        self.expect(Token::LBrace)?;
        self.skip_newlines();

        let mut arms = Vec::new();
        while !self.check(&Token::RBrace) {
            let start = self.cur_start();
            let arm = self.scoped(ScopeKind::Arm, start, Self::parse_match_arm)?;
            arms.push(arm);
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }

        self.expect(Token::RBrace)?;
        Ok(Stmt::Match { subject, arms })
    }

    /// `pattern [if guard] => { body }` or `pattern [if guard] => statement`.
    fn parse_match_arm(&mut self) -> Result<MatchArm, ParseError> {
        let pattern = self.parse_or_pattern()?;
        let guard = if self.check(&Token::If) {
            self.advance();
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect(Token::FatArrow)?;

        let body = if self.check(&Token::LBrace) {
            self.parse_block()?
        } else {
            let (line, col) = if self.pos < self.tokens.len() {
                (self.tokens[self.pos].line, self.tokens[self.pos].col)
            } else {
                (0, 0)
            };
            // `fn(...) { ... }` here is a lambda value, not a definition.
            let stmt = if self.check(&Token::Fn) && self.peek_token(1) == Token::LParen {
                Stmt::Expression(self.parse_expr()?)
            } else {
                self.parse_statement()?
            };
            vec![SpannedStmt::new(stmt, line, col)]
        };
        Ok(MatchArm {
            pattern,
            guard,
            body,
        })
    }

    /// `p1 | p2 | ...` (or a single pattern). Every alternative must bind
    /// the same names, since the arm's guard and body may use any of them.
    fn parse_or_pattern(&mut self) -> Result<Pattern, ParseError> {
        let first = self.parse_pattern()?;
        if !self.check(&Token::Bar) {
            return Ok(first);
        }
        let start = self.pos;
        let outer = std::mem::replace(&mut self.or_alternative, true);
        let mut alts = vec![first];
        let mut result = Ok(());
        while self.check(&Token::Bar) {
            self.advance();
            self.skip_newlines();
            match self.parse_pattern() {
                Ok(p) => alts.push(p),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        self.or_alternative = outer;
        result?;

        let names = |p: &Pattern| -> Vec<String> {
            let mut names: Vec<String> = p
                .binding_names()
                .into_iter()
                .filter(|n| !looks_like_variant(n))
                .map(str::to_string)
                .collect();
            names.sort();
            names
        };
        let expected = names(&alts[0]);
        for alt in &alts[1..] {
            let got = names(alt);
            if got != expected {
                let show = |ns: &[String]| {
                    if ns.is_empty() {
                        "no names".to_string()
                    } else {
                        ns.join(", ")
                    }
                };
                let mut err = self.error(&format!(
                    "every alternative of an or-pattern must bind the same names: the first binds {}, another binds {}",
                    show(&expected),
                    show(&got)
                ));
                // Point at the first `|`.
                if let Some(t) = self.tokens.get(start) {
                    err.line = t.line;
                    err.col = t.col;
                }
                return Err(err);
            }
        }
        Ok(Pattern::Or(alts))
    }

    fn parse_pattern(&mut self) -> Result<Pattern, ParseError> {
        self.nested(Self::parse_pattern_inner)
    }

    fn parse_pattern_inner(&mut self) -> Result<Pattern, ParseError> {
        match self.current_token() {
            Token::Ident(ref name) if name == "_" => {
                self.advance();
                Ok(Pattern::Wildcard)
            }
            Token::Ident(ref name) => {
                let name = name.clone();
                self.advance();

                // A variant of a module namespace: `geo.Circle(r)`, `geo.Dot`
                // (after `import "geo.fg" as geo`). The namespace stays in
                // the pattern: it matches only values that `geo.Circle`
                // builds, not a same-named variant of another type.
                if self.check(&Token::Dot) && self.namespaces.contains(&name) {
                    let receiver = self.note_prev(&name, Role::Ref);
                    self.advance();
                    let variant = self.expect_ident()?;
                    let member = self.note_prev(&variant, Role::Field);
                    if let (Some(ix), Some(member), Some(receiver)) =
                        (self.index.as_mut(), member, receiver)
                    {
                        ix.member_of(member, receiver);
                    }
                    let mut fields = Vec::new();
                    if self.check(&Token::LParen) {
                        self.advance();
                        while !self.check(&Token::RParen) {
                            fields.push(self.parse_or_pattern()?);
                            if self.check(&Token::Comma) {
                                self.advance();
                            }
                        }
                        self.expect(Token::RParen)?;
                    }
                    return Ok(Pattern::Constructor {
                        name: variant,
                        fields,
                        namespace: Some(name),
                    });
                }

                // Check for constructor pattern: Name(fields...)
                if self.check(&Token::LParen) {
                    self.note_prev(&name, Role::Ref);
                    self.advance();
                    let mut fields = Vec::new();
                    while !self.check(&Token::RParen) {
                        fields.push(self.parse_or_pattern()?);
                        if self.check(&Token::Comma) {
                            self.advance();
                        }
                    }
                    self.expect(Token::RParen)?;
                    Ok(Pattern::Constructor {
                        name,
                        fields,
                        namespace: None,
                    })
                } else if self.or_alternative {
                    // The first alternative defines this name (checked by
                    // `parse_or_pattern`): it is the same variable.
                    self.note_prev(&name, Role::Ref);
                    Ok(Pattern::Binding(name))
                } else {
                    let def = self.note_def(&name, DefKind::PatternBinding);
                    self.hoist(def);
                    Ok(Pattern::Binding(name))
                }
            }
            // Negative number literal: `-1 => ...`.
            Token::Minus => {
                self.advance();
                match self.current_token() {
                    Token::Int(n) => {
                        self.advance();
                        Ok(Pattern::Literal(Expr::Int(n.wrapping_neg())))
                    }
                    Token::Float(n) => {
                        self.advance();
                        Ok(Pattern::Literal(Expr::Float(-n)))
                    }
                    _ => Err(self.error("expected a number after '-' in pattern")),
                }
            }
            Token::Int(n) => {
                let n = n;
                self.advance();
                Ok(Pattern::Literal(Expr::Int(n)))
            }
            Token::Float(n) => {
                let n = n;
                self.advance();
                Ok(Pattern::Literal(Expr::Float(n)))
            }
            Token::StringLit(ref s) => {
                let s = literal_braces(s).into_owned();
                self.advance();
                Ok(Pattern::Literal(Expr::StringLit(s)))
            }
            Token::True => {
                self.advance();
                Ok(Pattern::Literal(Expr::Bool(true)))
            }
            Token::False => {
                self.advance();
                Ok(Pattern::Literal(Expr::Bool(false)))
            }
            _ => Err(self.error("expected pattern")),
        }
    }

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::For)?;
        let start = self.prev_span().start;
        self.scoped(ScopeKind::Loop, start, Self::parse_for_rest)
    }

    fn parse_for_rest(&mut self) -> Result<Stmt, ParseError> {
        if self.check(&Token::Each) {
            self.advance();
        }
        let var = self.expect_ident()?;
        let def1 = self.note_def(&var, DefKind::LoopVariable);
        // Check for key, value syntax
        let (var2, def2) = if self.check(&Token::Comma) {
            self.advance();
            let name = self.expect_ident()?;
            let def = self.note_def(&name, DefKind::LoopVariable);
            (Some(name), def)
        } else {
            (None, None)
        };
        self.expect(Token::In)?;
        let iterable = self.parse_expr()?;
        // The loop variables are in scope in the body, not in the iterable.
        let body_start = self.cur_start();
        self.set_visible(def1, body_start);
        self.set_visible(def2, body_start);
        let body = self.parse_block()?;

        Ok(Stmt::For {
            var,
            var2,
            iterable,
            body,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::While)?;
        let condition = self.parse_expr()?;
        let body = self.parse_block()?;

        Ok(Stmt::While { condition, body })
    }

    fn parse_loop(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Loop)?;
        let body = self.parse_block()?;
        Ok(Stmt::Loop { body })
    }

    fn parse_spawn(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Spawn)?;
        let body = self.parse_block()?;
        Ok(Stmt::Spawn { body })
    }

    fn parse_squad(&mut self) -> Result<Stmt, ParseError> {
        self.expect(Token::Squad)?;
        let body = self.parse_block()?;
        Ok(Stmt::Squad { body })
    }

    fn parse_decorator_or_fn(&mut self) -> Result<Stmt, ParseError> {
        let decorator = self.parse_decorator()?;
        self.skip_newlines();

        // @server is always a standalone config decorator
        if decorator.name == "server" {
            return Ok(Stmt::DecoratorStmt(decorator));
        }

        if self.check(&Token::Fn) || self.check(&Token::Define) {
            self.parse_fn_def(vec![decorator])
        } else if self.check(&Token::At) {
            let mut decorators = vec![decorator];
            while self.check(&Token::At) {
                decorators.push(self.parse_decorator()?);
                self.skip_newlines();
            }
            if self.check(&Token::Fn) || self.check(&Token::Define) {
                self.parse_fn_def(decorators)
            } else {
                Ok(Stmt::DecoratorStmt(decorators.pop().ok_or_else(|| {
                    self.error("internal: empty decorator list")
                })?))
            }
        } else {
            // Standalone decorator
            Ok(Stmt::DecoratorStmt(decorator))
        }
    }

    fn parse_decorator(&mut self) -> Result<Decorator, ParseError> {
        self.expect(Token::At)?;
        let name = self.expect_ident()?;

        let args = if self.check(&Token::LParen) {
            self.advance();
            let mut args = Vec::new();
            while !self.check(&Token::RParen) {
                // Try named arg: key: value. Keys follow the object-literal
                // rule, so soft keywords work too (`@tool(timeout: 5)`).
                let saved_pos = self.pos;
                match self.expect_ident() {
                    Ok(key) if self.check(&Token::Colon) => {
                        self.advance();
                        let value = self.parse_expr()?;
                        args.push(DecoratorArg::Named(key, value));
                    }
                    _ => {
                        // Not a named arg, backtrack
                        self.pos = saved_pos;
                        let expr = self.parse_expr()?;
                        args.push(DecoratorArg::Positional(expr));
                    }
                }

                if self.check(&Token::Comma) {
                    self.advance();
                }
            }
            self.expect(Token::RParen)?;
            args
        } else {
            Vec::new()
        };

        Ok(Decorator { name, args })
    }

    fn parse_expr_or_assign(&mut self) -> Result<Stmt, ParseError> {
        let expr = self.parse_expr()?;

        if self.check(&Token::Eq) {
            self.advance();
            let value = self.parse_expr()?;
            Ok(Stmt::Assign {
                target: expr,
                value,
            })
        } else if self.check(&Token::PlusEq)
            || self.check(&Token::MinusEq)
            || self.check(&Token::StarEq)
            || self.check(&Token::SlashEq)
            || self.check(&Token::PercentEq)
        {
            let op = match self.current_token() {
                Token::PlusEq => BinOp::Add,
                Token::MinusEq => BinOp::Sub,
                Token::StarEq => BinOp::Mul,
                Token::SlashEq => BinOp::Div,
                Token::PercentEq => BinOp::Mod,
                _ => unreachable!(),
            };
            self.advance();
            let rhs = self.parse_expr()?;
            Ok(Stmt::Assign {
                target: expr.clone(),
                value: Expr::BinOp {
                    left: Box::new(expr),
                    op,
                    right: Box::new(rhs),
                },
            })
        } else {
            Ok(Stmt::Expression(expr))
        }
    }

    // ========== Expression Parsing (Pratt) ==========

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.nested(Self::parse_query_chain)
    }

    fn parse_query_chain(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_pipeline()?;

        if self.check(&Token::Where) {
            expr = self.parse_where_filter_suffix(expr)?;
        }

        if self.check(&Token::PipeRight) {
            let mut steps = Vec::new();
            while self.check(&Token::PipeRight) {
                self.advance();
                steps.push(self.parse_pipe_step()?);
            }
            expr = Expr::PipeChain {
                source: Box::new(expr),
                steps,
            };
        }

        Ok(expr)
    }

    /// Pipeline: expr |> expr |> expr
    fn parse_pipeline(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_or()?;

        while self.check(&Token::Pipe) {
            self.advance();
            let func = self.parse_or()?;
            expr = Expr::Pipeline {
                value: Box::new(expr),
                function: Box::new(func),
            };
        }

        Ok(expr)
    }

    fn parse_where_filter_suffix(&mut self, source: Expr) -> Result<Expr, ParseError> {
        self.expect(Token::Where)?;
        let field = self.expect_ident()?;
        self.note_prev(&field, Role::Field);
        let op = self.parse_query_compare_op()?;
        let value = self.parse_pipeline()?;
        Ok(Expr::WhereFilter {
            source: Box::new(source),
            field,
            op,
            value: Box::new(value),
        })
    }

    fn parse_pipe_step(&mut self) -> Result<PipeStep, ParseError> {
        match self.current_token() {
            Token::Keep => {
                self.advance();
                self.expect(Token::Where)?;
                Ok(PipeStep::Keep(Box::new(self.parse_pipe_keep_predicate()?)))
            }
            Token::Ident(ref name) if name == "sort" => {
                self.advance();
                let field = if self.check(&Token::By) {
                    self.advance();
                    let field = self.expect_ident()?;
                    self.note_prev(&field, Role::Field);
                    Some(field)
                } else {
                    None
                };
                Ok(PipeStep::Sort(field))
            }
            Token::Take => {
                self.advance();
                Ok(PipeStep::Take(Box::new(self.parse_pipeline()?)))
            }
            _ => Ok(PipeStep::Apply(Box::new(self.parse_pipeline()?))),
        }
    }

    fn parse_pipe_keep_predicate(&mut self) -> Result<Expr, ParseError> {
        let field = self.expect_ident()?;
        self.note_prev(&field, Role::Field);
        let predicate = if self.is_query_compare_op() {
            let op = self.parse_query_compare_op()?;
            let rhs = self.parse_pipeline()?;
            Expr::BinOp {
                left: Box::new(Expr::FieldAccess {
                    object: Box::new(Expr::Ident("it".to_string())),
                    field,
                }),
                op,
                right: Box::new(rhs),
            }
        } else {
            Expr::FieldAccess {
                object: Box::new(Expr::Ident("it".to_string())),
                field,
            }
        };

        Ok(Expr::Lambda {
            params: vec![Param::plain("it", None, None)],
            body: vec![SpannedStmt::unspanned(Stmt::Return(Some(predicate)))],
        })
    }

    fn is_query_compare_op(&self) -> bool {
        matches!(
            self.current_token(),
            Token::EqEq | Token::NotEq | Token::Lt | Token::Gt | Token::LtEq | Token::GtEq
        )
    }

    fn parse_query_compare_op(&mut self) -> Result<BinOp, ParseError> {
        let op = match self.current_token() {
            Token::EqEq => BinOp::Eq,
            Token::NotEq => BinOp::NotEq,
            Token::Lt => BinOp::Lt,
            Token::Gt => BinOp::Gt,
            Token::LtEq => BinOp::LtEq,
            Token::GtEq => BinOp::GtEq,
            _ => return Err(self.error("expected comparison operator after query field")),
        };
        self.advance();
        Ok(op)
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and()?;
        while self.check(&Token::Or) {
            self.advance();
            let right = self.parse_and()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op: BinOp::Or,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_equality()?;
        while self.check(&Token::And) {
            self.advance();
            let right = self.parse_equality()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op: BinOp::And,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.current_token() {
                Token::EqEq => BinOp::Eq,
                Token::NotEq => BinOp::NotEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_comparison()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_addition()?;
        loop {
            let op = match self.current_token() {
                Token::Lt => BinOp::Lt,
                Token::Gt => BinOp::Gt,
                Token::LtEq => BinOp::LtEq,
                Token::GtEq => BinOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_addition()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_addition(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match self.current_token() {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplication()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.current_token() {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                Token::Percent => BinOp::Mod,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::BinOp {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        self.nested(Self::parse_unary_inner)
    }

    fn parse_unary_inner(&mut self) -> Result<Expr, ParseError> {
        self.soften_keyword(false);
        if let Some(err) = self.removed_expression_form() {
            return Err(err);
        }
        match self.current_token() {
            Token::Await | Token::Hold => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Await(Box::new(operand)))
            }
            Token::Must => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Must(Box::new(operand)))
            }
            Token::Freeze => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Freeze(Box::new(operand)))
            }
            Token::Ask => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Ask(Box::new(operand)))
            }
            Token::DotDotDot => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::Spread(Box::new(operand)))
            }
            Token::Minus => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::UnaryOp {
                    op: UnaryOp::Neg,
                    operand: Box::new(operand),
                })
            }
            Token::Not => {
                self.advance();
                let operand = self.parse_unary()?;
                Ok(Expr::UnaryOp {
                    op: UnaryOp::Not,
                    operand: Box::new(operand),
                })
            }
            _ => self.parse_postfix(),
        }
    }

    /// Postfix: calls, field access, indexing, try (?)
    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        // The occurrence of a bare identifier receiver (`m` in `m.f`).
        let ident_occ = match (&expr, self.index.as_ref()) {
            (Expr::Ident(name), Some(ix)) => ix.last_occurrence_named(name),
            _ => None,
        };

        loop {
            match self.current_token() {
                Token::LParen => {
                    self.advance();
                    let args = self.parse_call_args()?;
                    self.expect(Token::RParen)?;
                    expr = Expr::Call {
                        function: Box::new(expr),
                        args,
                    };
                }
                Token::Dot => {
                    self.advance();
                    let field = self.expect_ident()?;
                    let field_occ = self.note_prev(&field, Role::Field);
                    // `name.member`: remember the receiver's occurrence so
                    // a namespace member (`import "m" as m; m.f`) can be
                    // resolved to the module's definition.
                    if let (Expr::Ident(_), Some(field_occ), Some(object_occ)) =
                        (&expr, field_occ, ident_occ)
                    {
                        if let Some(ix) = self.index.as_mut() {
                            ix.member_of(field_occ, object_occ);
                        }
                    }
                    if let Expr::Ident(ns) = &expr {
                        if self.namespaces.contains(ns)
                            && !self.in_clause
                            && field.chars().next().is_some_and(|c| c.is_uppercase())
                            && self.check(&Token::LBrace)
                            && self.brace_opens_struct_fields()
                        {
                            let namespace = ns.clone();
                            let fields = self.parse_struct_fields()?;
                            expr = Expr::StructInit {
                                name: field,
                                fields,
                                namespace: Some(namespace),
                            };
                            continue;
                        }
                    }
                    expr = Expr::FieldAccess {
                        object: Box::new(expr),
                        field,
                    };
                }
                Token::LBracket => {
                    self.advance();
                    let index = self.parse_expr()?;
                    self.expect(Token::RBracket)?;
                    expr = Expr::Index {
                        object: Box::new(expr),
                        index: Box::new(index),
                    };
                }
                Token::Question => {
                    self.advance();
                    expr = Expr::Try(Box::new(expr));
                }
                _ => break,
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match self.current_token() {
            Token::Int(n) => {
                let n = n;
                self.advance();
                Ok(Expr::Int(n))
            }
            Token::Float(n) => {
                let n = n;
                self.advance();
                Ok(Expr::Float(n))
            }
            Token::True => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            Token::False => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            Token::NullLit => {
                self.advance();
                Ok(Expr::Ident("null".to_string()))
            }

            Token::Spawn => {
                self.advance();
                let body = self.parse_block()?;
                Ok(Expr::Spawn(body))
            }

            Token::Squad => {
                self.advance();
                let body = self.parse_block()?;
                Ok(Expr::Squad(body))
            }

            Token::StringLit(ref s) => {
                let s = s.clone();
                self.advance();
                if s.contains('{') && s.contains('}') {
                    let token = self.pos - 1;
                    self.parse_string_interpolation(&s, token)
                } else {
                    Ok(Expr::StringLit(literal_braces(&s).into_owned()))
                }
            }

            Token::RawStringLit(ref s) => {
                let s = s.clone();
                self.advance();
                Ok(Expr::StringLit(s))
            }

            // Allow 'any' keyword as identifier in expression context (builtin function)
            Token::Any => {
                self.advance();
                self.note_prev("any", Role::Ref);
                Ok(Expr::Ident("any".to_string()))
            }

            // Allow `set` keyword as identifier in expression context so that
            // `set(...)` parses as a call to the set() constructor. Statement-level
            // `set name to ...` is handled earlier in parse_statement.
            Token::Set => {
                self.advance();
                self.note_prev("set", Role::Ref);
                Ok(Expr::Ident("set".to_string()))
            }

            // craft Person { name: "Alice", age: 30 }
            Token::Craft => {
                self.advance();
                let name = self.expect_ident()?;
                self.note_prev(&name, Role::TypeRef);
                let fields = self.parse_struct_fields()?;
                Ok(Expr::StructInit {
                    name,
                    fields,
                    namespace: None,
                })
            }

            Token::Ident(ref name) => {
                let name = name.clone();
                self.advance();

                // Check for struct init: Name { field: value }
                if name.chars().next().is_some_and(|c| c.is_uppercase())
                    && !self.in_clause
                    && self.check(&Token::LBrace)
                    && self.brace_opens_struct_fields()
                {
                    self.note_prev(&name, Role::TypeRef);
                    let fields = self.parse_struct_fields()?;
                    Ok(Expr::StructInit {
                        name,
                        fields,
                        namespace: None,
                    })
                } else {
                    self.note_prev(&name, Role::Ref);
                    Ok(Expr::Ident(name))
                }
            }

            Token::LParen => {
                self.advance();
                let first = self.parse_expr()?;
                if self.check(&Token::Comma) {
                    // Tuple: (e1, e2, ...) or (e1,)
                    self.advance();
                    let mut items = vec![first];
                    self.skip_newlines();
                    while !self.check(&Token::RParen) {
                        items.push(self.parse_expr()?);
                        self.skip_newlines();
                        if self.check(&Token::Comma) {
                            self.advance();
                        }
                        self.skip_newlines();
                    }
                    self.expect(Token::RParen)?;
                    Ok(Expr::Tuple(items))
                } else {
                    // Grouping: (expr)
                    self.expect(Token::RParen)?;
                    Ok(first)
                }
            }

            Token::LBrace => {
                // Object literal or block — disambiguate
                self.parse_object_or_block()
            }

            Token::LBracket => {
                // Array literal
                self.advance();
                let mut elements = Vec::new();
                self.skip_newlines();
                while !self.check(&Token::RBracket) {
                    elements.push(self.parse_expr()?);
                    self.skip_newlines();
                    if self.check(&Token::Comma) {
                        self.advance();
                    }
                    self.skip_newlines();
                }
                self.expect(Token::RBracket)?;
                Ok(Expr::Array(elements))
            }

            Token::If => {
                // if-expression: if cond { expr } else { expr }
                self.advance();
                let cond = self.parse_expr()?;
                let then_body = self.parse_block()?;
                self.skip_newlines();
                let else_body = if self.check_else_keyword() {
                    self.advance();
                    if self.check(&Token::If) {
                        // `else if ...`: the nested if-expression is the
                        // else branch's value.
                        let (line, col) = self
                            .tokens
                            .get(self.pos)
                            .map_or((0, 0), |t| (t.line, t.col));
                        let nested = self.parse_primary()?;
                        Some(vec![SpannedStmt::new(Stmt::Expression(nested), line, col)])
                    } else {
                        Some(self.parse_block()?)
                    }
                } else {
                    None
                };
                // Wrap as block expression
                Ok(Expr::Block(vec![SpannedStmt::unspanned(Stmt::If {
                    condition: cond,
                    then_body,
                    else_body,
                })]))
            }

            Token::Type => {
                self.advance();
                self.note_prev("type", Role::Ref);
                Ok(Expr::Ident("type".to_string()))
            }

            Token::Select => {
                self.advance();
                self.note_prev("select", Role::Ref);
                Ok(Expr::Ident("select".to_string()))
            }

            Token::Fn => {
                self.advance();
                let start = self.prev_span().start;
                self.scoped(ScopeKind::Lambda, start, |p| {
                    p.expect(Token::LParen)?;
                    let params = p.parse_params()?;
                    p.expect(Token::RParen)?;
                    let body = p.parse_block()?;
                    Ok(Expr::Lambda { params, body })
                })
            }

            Token::Match => {
                // match-expression: its value is the taken arm's value
                // (`eval_block_value` / `compile_block_value`).
                let (line, col) = self.current_pos();
                let match_stmt = self.parse_match()?;
                Ok(Expr::Block(vec![SpannedStmt::new(match_stmt, line, col)]))
            }

            Token::When => {
                let when_stmt = self.parse_when()?;
                Ok(Expr::Block(vec![SpannedStmt::unspanned(when_stmt)]))
            }

            Token::Safe => {
                let safe_stmt = self.parse_safe_block()?;
                Ok(Expr::Block(vec![SpannedStmt::unspanned(safe_stmt)]))
            }

            _ => Err(self.error(&format!("unexpected token: {:?}", self.current_token()))),
        }
    }

    /// `token` is the index of the string literal token (for the index).
    fn parse_string_interpolation(&mut self, s: &str, token: usize) -> Result<Expr, ParseError> {
        let mut parts = Vec::new();
        let mut chars = s.chars().enumerate().peekable();
        let mut current = String::new();

        while let Some((_, ch)) = chars.next() {
            if ch == '{' && chars.peek().map(|(_, c)| *c) == Some('}') {
                // `"{}"` (an empty JSON object, a format placeholder) is
                // text: there is no expression to interpolate.
                chars.next();
                current.push_str("{}");
            } else if ch == '{'
                && (Self::is_quantifier_braces(chars.clone().map(|(_, c)| c))
                    || current.ends_with("\\p")
                    || current.ends_with("\\P"))
            {
                // `{4}`, `{2,}`, `{1,3}`: a regex quantifier, not an
                // expression (interpolating a bare number is pointless).
                // `\p{L}`, `\P{Lu}`: a regex Unicode class.
                current.push('{');
                for (_, inner) in chars.by_ref() {
                    current.push(inner);
                    if inner == '}' {
                        break;
                    }
                }
            } else if ch == '{' {
                if !current.is_empty() {
                    parts.push(StringPart::Literal(
                        literal_braces(&std::mem::take(&mut current)).into_owned(),
                    ));
                }
                let mut expr_str = String::new();
                let mut expr_start = None;
                let mut depth = 1;
                for (i, inner) in chars.by_ref() {
                    if inner == '{' {
                        depth += 1;
                    }
                    if inner == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    expr_start.get_or_insert(i);
                    expr_str.push(inner);
                }
                if depth != 0 {
                    return Err(self.error("unterminated interpolation expression"));
                }

                let leading = expr_str.chars().take_while(|c| c.is_whitespace()).count();
                let expr_str = expr_str.trim();
                if expr_str.is_empty() {
                    return Err(self.error("empty interpolation expression"));
                }

                // Value index of the first char of the trimmed expression.
                let start = expr_start.unwrap_or(0) + leading;
                let parsed = self.parse_interpolation_expr(expr_str, token, start)?;
                parts.push(StringPart::Expr(parsed));
            } else if ch == '}' {
                return Err(self.error("unexpected '}' in string literal"));
            } else {
                current.push(ch);
            }
        }

        if !current.is_empty() {
            parts.push(StringPart::Literal(literal_braces(&current).into_owned()));
        }

        if parts.len() == 1 {
            if let StringPart::Literal(s) = &parts[0] {
                return Ok(Expr::StringLit(s.clone()));
            }
        }

        Ok(Expr::StringInterp(parts))
    }

    /// After a `{` in a string: whether `digits[,digits]}` follows.
    fn is_quantifier_braces(rest: impl Iterator<Item = char>) -> bool {
        let mut digits_before = 0;
        let mut comma = false;
        for c in rest {
            match c {
                '0'..='9' => {
                    if !comma {
                        digits_before += 1;
                    }
                }
                ',' if !comma => comma = true,
                '}' => return digits_before > 0,
                _ => return false,
            }
        }
        false
    }

    /// Parse one `{expr}` of an interpolated string. `token` is the string
    /// literal's token index and `value_start` the index (in the string's
    /// value, after escape processing) of the expression's first char;
    /// both are used only to place the expression's names in the index.
    fn parse_interpolation_expr(
        &mut self,
        expr_source: &str,
        token: usize,
        value_start: usize,
    ) -> Result<Expr, ParseError> {
        let mut lexer = Lexer::new(expr_source);
        let tokens = lexer.tokenize().map_err(|e| {
            self.error(&format!(
                "invalid interpolation expression '{{{}}}': {}",
                expr_source, e.message
            ))
        })?;

        let mut parser = if self.index.is_some() {
            Parser::with_index(tokens, expr_source)
        } else {
            Parser::new(tokens)
        };
        let expr = parser.parse_expr().map_err(|e| {
            self.error(&format!(
                "invalid interpolation expression '{{{}}}': {}",
                expr_source, e.message
            ))
        })?;
        parser.skip_newlines();
        if !parser.is_at_end() {
            return Err(self.error(&format!(
                "invalid interpolation expression '{{{}}}': trailing tokens",
                expr_source
            )));
        }

        if let Some(nested) = parser.take_index() {
            let columns = self.string_value_columns(token);
            let line = self.tokens.get(token).map_or(0, |t| t.line);
            let map = |pos: Pos| {
                // Nested positions are 1-based within `expr_source`, which
                // is one line (string literals cannot span lines).
                let value_index = value_start + pos.col.saturating_sub(1);
                let col = columns
                    .get(value_index)
                    .copied()
                    .or_else(|| columns.last().map(|c| c + 1))
                    .unwrap_or(0);
                Pos::new(line, col)
            };
            if let Some(ix) = self.index.as_mut() {
                ix.merge_nested(nested, &map);
            }
        }

        Ok(expr)
    }

    /// Source column of each char of a string literal's value (plus one
    /// past the end), accounting for two-char escapes like `\"`.
    fn string_value_columns(&self, token: usize) -> Vec<usize> {
        let (Some(source), Some(tok)) = (self.source.as_ref(), self.tokens.get(token)) else {
            return Vec::new();
        };
        let raw = source.get(tok.offset..tok.offset + tok.len).unwrap_or(&[]);
        let mut columns = Vec::new();
        // Skip the opening quote.
        let mut i = 1;
        while i + 1 < raw.len() {
            columns.push(tok.col + i);
            i += if raw[i] == '\\' {
                crate::lexer::escape_source_len(raw, i)
            } else {
                1
            };
        }
        columns.push(tok.col + i);
        columns
    }

    fn parse_object_or_block(&mut self) -> Result<Expr, ParseError> {
        self.expect(Token::LBrace)?;
        self.skip_newlines();

        // Empty braces = empty object
        if self.check(&Token::RBrace) {
            self.advance();
            return Ok(Expr::Object(Vec::new()));
        }

        // Peek ahead: if we see `ident:` or `"string":` it's an object literal
        if matches!(self.current_token(), Token::StringLit(_))
            || soft::name_word(&self.current_token()).is_some()
        {
            let saved = self.pos;
            self.advance();
            if self.check(&Token::Colon) {
                self.pos = saved;
                return self.parse_object_fields();
            }
            self.pos = saved;
        }

        // Otherwise it's a block
        let start = self.prev_span().start;
        self.scoped(ScopeKind::Block, start, |p| {
            let mut stmts = Vec::new();
            while !p.check(&Token::RBrace) {
                let (line, col) = p.current_pos();
                let stmt = p.parse_statement()?;
                stmts.push(SpannedStmt::new(stmt, line, col));
                p.skip_newlines();
            }
            p.expect(Token::RBrace)?;
            Ok(Expr::Block(stmts))
        })
    }

    fn parse_object_fields(&mut self) -> Result<Expr, ParseError> {
        let mut fields = Vec::new();

        while !self.check(&Token::RBrace) {
            let key = match self.current_token() {
                Token::StringLit(s) => {
                    self.advance();
                    literal_braces(&s).into_owned()
                }
                _ => {
                    let key = self.expect_ident()?;
                    self.note_prev(&key, Role::Field);
                    key
                }
            };
            self.expect(Token::Colon)?;
            let value = self.parse_expr()?;
            fields.push((key, value));
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }

        self.expect(Token::RBrace)?;
        Ok(Expr::Object(fields))
    }

    // ========== Helpers ==========

    fn parse_block(&mut self) -> Result<Vec<SpannedStmt>, ParseError> {
        self.skip_newlines();
        self.expect(Token::LBrace)?;
        let start = self.prev_span().start;
        self.scoped(ScopeKind::Block, start, Self::parse_block_rest)
    }

    /// The statements of a block whose `{` was consumed, through its `}`.
    fn parse_block_rest(&mut self) -> Result<Vec<SpannedStmt>, ParseError> {
        self.skip_newlines();

        let mut stmts = Vec::new();
        while !self.check(&Token::RBrace) {
            let (line, col) = self.current_pos();
            let stmt = self.parse_statement()?;
            stmts.push(SpannedStmt::new(stmt, line, col));
            self.skip_newlines();
        }

        self.expect(Token::RBrace)?;
        Ok(stmts)
    }

    /// Parameters, visible from the start of the enclosing (function or
    /// lambda) scope.
    fn parse_params(&mut self) -> Result<Vec<Param>, ParseError> {
        self.parse_params_in(false)
    }

    /// Parameters of a function, or of a method of an `impl` block when
    /// `in_method`: there a first parameter named `it` (or `self`) is the
    /// receiver, and only it may be declared `mut` (`fn inc(mut it)`).
    fn parse_params_in(&mut self, in_method: bool) -> Result<Vec<Param>, ParseError> {
        let mut params = Vec::new();
        while !self.check(&Token::RParen) {
            let declared_mut = self.check(&Token::Mut);
            if declared_mut {
                self.advance();
            }
            let name = self.expect_ident()?;
            let is_receiver =
                in_method && params.is_empty() && crate::semantics::is_receiver_name(&name);
            if declared_mut && !is_receiver {
                return Err(self.error(crate::semantics::MUT_PARAM_NOT_RECEIVER));
            }
            let kind = match (is_receiver, declared_mut) {
                (true, true) => ParamKind::MutReceiver,
                (true, false) => ParamKind::Receiver,
                _ => ParamKind::Plain,
            };
            let def = self.note_def(&name, DefKind::Parameter);
            self.hoist(def);

            let type_ann = if self.check(&Token::Colon) {
                self.advance();
                Some(self.parse_type_ann()?)
            } else {
                None
            };

            let default = if self.check(&Token::Eq) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };

            params.push(Param {
                name,
                type_ann,
                default,
                kind,
            });

            if self.check(&Token::Comma) {
                self.advance();
            }
        }
        Ok(params)
    }

    fn parse_call_args(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        self.skip_newlines();
        while !self.check(&Token::RParen) {
            args.push(self.parse_expr()?);
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }
        Ok(args)
    }

    fn parse_type_ann(&mut self) -> Result<TypeAnn, ParseError> {
        self.nested(Self::parse_type_ann_inner)
    }

    /// A type annotation that must be the whole input (see
    /// `parser::parse_type_annotation`).
    pub(crate) fn parse_standalone_type(&mut self) -> Result<TypeAnn, ParseError> {
        let ann = self.parse_type_ann()?;
        self.skip_newlines();
        if !self.is_at_end() {
            return Err(self.error(&format!("unexpected {:?} after type", self.current_token())));
        }
        Ok(ann)
    }

    fn parse_type_ann_inner(&mut self) -> Result<TypeAnn, ParseError> {
        match self.current_token() {
            Token::LBracket => {
                self.advance();
                let inner = self.parse_type_ann()?;
                self.expect(Token::RBracket)?;
                Ok(TypeAnn::Array(Box::new(inner)))
            }
            Token::Question => {
                self.advance();
                let inner = self.parse_type_ann()?;
                Ok(TypeAnn::Optional(Box::new(inner)))
            }
            Token::Ident(ref name) if matches!(self.current_token(), Token::Ident(_)) => {
                let name = name.clone();
                self.advance();
                self.note_prev(&name, Role::TypeRef);
                if self.check(&Token::Lt) {
                    self.advance();
                    let mut type_args = Vec::new();
                    while !self.check_type_args_close() {
                        type_args.push(self.parse_type_ann()?);
                        if self.check(&Token::Comma) {
                            self.advance();
                        }
                    }
                    self.expect_type_args_close()?;
                    Ok(TypeAnn::Generic(name, type_args))
                } else {
                    Ok(TypeAnn::Simple(name))
                }
            }
            // Function type: fn(A, B) -> R. Without `-> R` the function's
            // result is unconstrained (`Any`).
            Token::Fn => {
                self.advance();
                self.expect(Token::LParen)?;
                let mut params = Vec::new();
                while !self.check(&Token::RParen) {
                    params.push(self.parse_type_ann()?);
                    if self.check(&Token::Comma) {
                        self.advance();
                    } else if !self.check(&Token::RParen) {
                        return Err(self.error(&format!(
                            "expected ',' or ')' in function type, got {:?}",
                            self.current_token()
                        )));
                    }
                }
                self.expect(Token::RParen)?;
                let ret = if self.check(&Token::Arrow) {
                    self.advance();
                    self.parse_type_ann()?
                } else {
                    TypeAnn::Simple("Any".into())
                };
                Ok(TypeAnn::Function(params, Box::new(ret)))
            }
            // Tuple type (A, B), or a parenthesized type (A).
            Token::LParen => {
                self.advance();
                let mut items = Vec::new();
                let mut trailing_comma = false;
                while !self.check(&Token::RParen) {
                    items.push(self.parse_type_ann()?);
                    trailing_comma = false;
                    if self.check(&Token::Comma) {
                        self.advance();
                        trailing_comma = true;
                    } else if !self.check(&Token::RParen) {
                        return Err(self.error(&format!(
                            "expected ',' or ')' in tuple type, got {:?}",
                            self.current_token()
                        )));
                    }
                }
                self.expect(Token::RParen)?;
                if items.len() == 1 && !trailing_comma {
                    Ok(items.pop().unwrap_or(TypeAnn::Tuple(Vec::new())))
                } else {
                    Ok(TypeAnn::Tuple(items))
                }
            }
            Token::NullLit => {
                self.advance();
                Ok(TypeAnn::Simple("Null".into()))
            }
            Token::IntType => {
                self.advance();
                Ok(TypeAnn::Simple("Int".into()))
            }
            Token::FloatType => {
                self.advance();
                Ok(TypeAnn::Simple("Float".into()))
            }
            Token::StringType => {
                self.advance();
                Ok(TypeAnn::Simple("String".into()))
            }
            Token::BoolType => {
                self.advance();
                Ok(TypeAnn::Simple("Bool".into()))
            }
            Token::JsonType => {
                self.advance();
                Ok(TypeAnn::Simple("Json".into()))
            }
            _ => Err(self.error(&format!("expected type, got {:?}", self.current_token()))),
        }
    }

    // ========== Token Navigation ==========

    fn current_token(&self) -> Token {
        self.tokens
            .get(self.pos)
            .map(|s| s.token.clone())
            .unwrap_or(Token::Eof)
    }

    /// At `{` after a capitalised name: whether it opens struct-literal
    /// fields (`}` or `field:` next, newlines skipped) rather than a block.
    /// `if c == QUOTE {` followed by a statement is a block, so a
    /// capitalised constant can end an `if`/`while` condition.
    /// `{ field: value, ... }` of a struct literal, at the `{`.
    fn parse_struct_fields(&mut self) -> Result<Vec<(String, Expr)>, ParseError> {
        self.expect(Token::LBrace)?;
        self.skip_newlines();
        let mut fields = Vec::new();
        while !self.check(&Token::RBrace) {
            let field_name = self.expect_ident()?;
            self.note_prev(&field_name, Role::Field);
            self.expect(Token::Colon)?;
            let value = self.parse_expr()?;
            fields.push((field_name, value));
            self.skip_newlines();
            if self.check(&Token::Comma) {
                self.advance();
            }
            self.skip_newlines();
        }
        self.expect(Token::RBrace)?;
        Ok(fields)
    }

    fn brace_opens_struct_fields(&self) -> bool {
        let mut offset = 1;
        while self.peek_token(offset) == Token::Newline {
            offset += 1;
        }
        match self.peek_token(offset) {
            Token::RBrace => true,
            Token::Eof => false,
            _ => self.peek_token(offset + 1) == Token::Colon,
        }
    }

    fn peek_token(&self, offset: usize) -> Token {
        self.tokens
            .get(self.pos + offset)
            .map(|s| s.token.clone())
            .unwrap_or(Token::Eof)
    }

    /// At the `>` closing a type argument list. `>>` (lexed as one token)
    /// closes two nested lists: `Option<Option<Int>>`.
    fn check_type_args_close(&self) -> bool {
        self.check(&Token::Gt) || self.check(&Token::PipeRight)
    }

    fn expect_type_args_close(&mut self) -> Result<(), ParseError> {
        if self.check(&Token::PipeRight) {
            // Consume the first `>` of `>>`: the token becomes the second.
            let tok = &mut self.tokens[self.pos];
            tok.token = Token::Gt;
            tok.col += 1;
            tok.offset += 1;
            tok.len = 1;
            return Ok(());
        }
        self.expect(Token::Gt)
    }

    fn is_type_definition_start(&self) -> bool {
        matches!(self.current_token(), Token::Type)
            && matches!(self.peek_token(1), Token::Ident(_))
            && matches!(self.peek_token(2), Token::Eq)
    }

    fn check(&self, expected: &Token) -> bool {
        std::mem::discriminant(&self.current_token()) == std::mem::discriminant(expected)
    }

    fn advance(&mut self) {
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
    }

    fn expect(&mut self, expected: Token) -> Result<(), ParseError> {
        if self.check(&expected) {
            self.advance();
            Ok(())
        } else {
            Err(self.error(&format!(
                "expected {:?}, got {:?}",
                expected,
                self.current_token()
            )))
        }
    }

    fn expect_ident(&mut self) -> Result<String, ParseError> {
        // Identifiers, soft keywords (`parser::soft`) and the few reserved
        // words always accepted as names here (`x.type`, `x.match`).
        let name = soft::name_word(&self.current_token());
        match name {
            Some(n) => {
                self.advance();
                Ok(n)
            }
            None => Err(self.error(&format!(
                "expected identifier, got {:?}",
                self.current_token()
            ))),
        }
    }

    /// Like expect_ident but also accepts type keywords (Int, Float, String, Bool, Null)
    /// for use in type definitions like `type StringOrInt = String | Int`.
    fn expect_ident_or_type_name(&mut self) -> Result<String, ParseError> {
        let name = match self.current_token() {
            Token::IntType => Some("Int".to_string()),
            Token::FloatType => Some("Float".to_string()),
            Token::StringType => Some("String".to_string()),
            Token::BoolType => Some("Bool".to_string()),
            Token::NullLit => Some("Null".to_string()),
            _ => None,
        };
        if let Some(n) = name {
            self.advance();
            return Ok(n);
        }
        self.expect_ident()
    }

    fn skip_newlines(&mut self) {
        while self.check(&Token::Newline) {
            self.advance();
        }
    }

    fn check_pipe_separator(&self) -> bool {
        self.check(&Token::Bar)
    }

    fn is_at_end(&self) -> bool {
        self.check(&Token::Eof)
    }

    fn error(&self, msg: &str) -> ParseError {
        let (line, col) = self
            .tokens
            .get(self.pos)
            .map(|s| (s.line, s.col))
            .unwrap_or((0, 0));
        ParseError {
            message: msg.to_string(),
            line,
            col,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}:{}] Parse error: {}",
            self.line, self.col, self.message
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_program(input: &str) -> Program {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().expect("lexing should succeed");
        let mut parser = Parser::new(tokens);
        parser.parse_program().expect("parsing should succeed")
    }

    #[test]
    fn import_names_can_be_renamed_with_as() {
        let program = parse_program("import { a, b as c, as as d } from \"m.fg\"");
        let Stmt::Import { path, names } = &program.statements[0].stmt else {
            panic!("expected an import");
        };
        assert_eq!(path, "m.fg");
        let names: Vec<(&str, &str)> = names
            .iter()
            .flatten()
            .map(|n| (n.name.as_str(), n.binding()))
            .collect();
        assert_eq!(names, [("a", "a"), ("b", "c"), ("as", "d")]);
        let err = parse_err("import { f as g } from native \"lib\"");
        assert!(
            err.message.contains("not supported in a native import"),
            "{}",
            err.message
        );
    }

    #[test]
    fn method_receivers_and_mut_it() {
        let program = parse_program(
            "impl C {\n    fn a(it, x) { x }\n    fn b(mut it) { it }\n    fn new(n) { n }\n}\nfn f(it) { it }",
        );
        let Stmt::ImplBlock { methods, .. } = &program.statements[0].stmt else {
            panic!("expected an impl block");
        };
        let kinds: Vec<Vec<ParamKind>> = methods
            .iter()
            .map(|m| match &m.stmt {
                Stmt::FnDef { params, .. } => params.iter().map(|p| p.kind).collect(),
                _ => panic!("expected a method"),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                vec![ParamKind::Receiver, ParamKind::Plain],
                vec![ParamKind::MutReceiver],
                vec![ParamKind::Plain],
            ]
        );
        let Stmt::FnDef { params, .. } = &program.statements[1].stmt else {
            panic!("expected a function");
        };
        assert_eq!(params[0].kind, ParamKind::Plain);
        for bad in [
            "fn f(mut it) { }",
            "impl C {\n    fn a(it, mut x) { }\n}",
            "impl C {\n    fn a(mut x) { }\n}",
            "let f = fn(mut it) { it }",
        ] {
            let e = parse_err(bad);
            assert!(
                e.message.contains("receiver can be declared `mut`"),
                "{bad}: {}",
                e.message
            );
        }
    }

    fn parse_err(input: &str) -> ParseError {
        let tokens = Lexer::new(input).tokenize().expect("lexing should succeed");
        match Parser::new(tokens).parse_program() {
            Ok(_) => panic!("expected a parse error for {input:.40}"),
            Err(e) => e,
        }
    }

    /// Found by `fuzz/` (parse target): a non-`name: "string"` entry in a
    /// `prompt` block made the parser loop forever.
    #[test]
    fn malformed_prompt_fields_are_errors_not_hangs() {
        let e = parse_err("prompt p(x) {\n    system: \"s\"\n    10\n}\n");
        assert!(e.message.contains("expected prompt field"), "{}", e.message);
        let e = parse_err("prompt p(x) {\n    user: 3\n}\n");
        assert!(e.message.contains("string literals"), "{}", e.message);
        let e = parse_err("prompt p(x) {\n    system: \"s\"\n");
        assert!(e.message.contains("expected prompt field"), "{}", e.message);
        parse_program("prompt p(x) {\n    system: \"s\"\n    user: \"u {x}\"\n}\n");
    }

    #[test]
    fn decorator_named_args_accept_soft_keywords() {
        let program = parse_program("@tool(\"d\", timeout: 5, to: x)\nfn f() {}");
        let Stmt::FnDef { decorators, .. } = &program.statements[0].stmt else {
            panic!("expected a function");
        };
        let keys: Vec<Option<&str>> = decorators[0]
            .args
            .iter()
            .map(|a| match a {
                DecoratorArg::Named(k, _) => Some(k.as_str()),
                DecoratorArg::Positional(_) => None,
            })
            .collect();
        assert_eq!(keys, [None, Some("timeout"), Some("to")]);
    }

    #[test]
    fn pathological_nesting_is_a_parse_error_not_a_stack_overflow() {
        // Run on a small stack: the guard must trip before it overflows.
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let n = 100_000;
                for src in [
                    format!("let x = {}1{}", "(".repeat(n), ")".repeat(n)),
                    format!("let x = {}1", "-".repeat(n)),
                    format!("let x = {}{}", "[".repeat(n), "]".repeat(n)),
                    format!("{}{}", "if true { ".repeat(n), "}".repeat(n)),
                ] {
                    let e = parse_err(&src);
                    assert!(e.message.contains("nested too deeply"), "{}", e.message);
                }
                // Reasonable nesting still parses.
                let ok = format!("let x = {}1{}", "(".repeat(100), ")".repeat(100));
                parse_program(&ok);
            })
            .expect("spawn")
            .join()
            .expect("no stack overflow");
    }

    #[test]
    fn check_between_bounds_are_not_a_logical_expression() {
        // Tests an edition 2026 form.
        let _edition =
            crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
        for src in [
            "check x between 1 and 10",
            "check x between 1 && 10",
            "check x between lo and hi + 1",
        ] {
            let program = parse_program(src);
            match &program.statements[0].stmt {
                Stmt::CheckStmt {
                    check_kind: CheckKind::Between(lo, hi),
                    ..
                } => {
                    assert!(
                        !matches!(lo, Expr::BinOp { op: BinOp::And, .. }),
                        "{}: lower bound swallowed the separator: {:?}",
                        src,
                        lo
                    );
                    assert!(
                        matches!(lo, Expr::Int(1) | Expr::Ident(_)),
                        "{}: {:?}",
                        src,
                        lo
                    );
                    assert!(
                        matches!(hi, Expr::Int(10) | Expr::BinOp { op: BinOp::Add, .. }),
                        "{}: {:?}",
                        src,
                        hi
                    );
                }
                other => panic!("{}: expected check between, got {:?}", src, other),
            }
        }
    }

    #[test]
    fn check_between_requires_and() {
        // Tests an edition 2026 form.
        let _edition =
            crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
        let mut lexer = Lexer::new("check x between 1 10");
        let tokens = lexer.tokenize().expect("lexing should succeed");
        let err = Parser::new(tokens)
            .parse_program()
            .expect_err("missing `and` must be a parse error");
        assert!(err.message.contains("expected 'and'"), "{}", err.message);
    }

    #[test]
    fn parses_expression_interpolation() {
        let program = parse_program(r#"let msg = "sum = {a + b}""#);
        let spanned = program.statements.first().expect("expected one statement");

        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::StringInterp(parts) => {
                    assert_eq!(parts.len(), 2);
                    match &parts[0] {
                        StringPart::Literal(s) => assert_eq!(s, "sum = "),
                        _ => panic!("first part should be literal"),
                    }
                    match &parts[1] {
                        StringPart::Expr(Expr::BinOp { op, .. }) => assert_eq!(*op, BinOp::Add),
                        other => panic!("expected binary expression, got {:?}", other),
                    }
                }
                other => panic!("expected interpolated string, got {:?}", other),
            },
            _ => panic!("expected let statement"),
        }
    }

    #[test]
    fn parses_field_access_interpolation() {
        let program = parse_program(r#"let msg = "name = {user.name}""#);
        let spanned = program.statements.first().expect("expected one statement");

        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::StringInterp(parts) => {
                    assert_eq!(parts.len(), 2);
                    match &parts[1] {
                        StringPart::Expr(Expr::FieldAccess { field, .. }) => {
                            assert_eq!(field, "name")
                        }
                        other => panic!("expected field access expression, got {:?}", other),
                    }
                }
                other => panic!("expected interpolated string, got {:?}", other),
            },
            _ => panic!("expected let statement"),
        }
    }

    #[test]
    fn rejects_invalid_interpolation_expression() {
        let mut lexer = Lexer::new(r#"let msg = "{a + }""#);
        let tokens = lexer.tokenize().expect("lexing should succeed");
        let mut parser = Parser::new(tokens);
        let err = parser.parse_program().expect_err("parsing should fail");
        assert!(err.message.contains("invalid interpolation expression"));
    }

    #[test]
    fn parses_where_filter_expression() {
        let program = parse_program("let adults = users where age >= 18");
        let spanned = program.statements.first().expect("expected one statement");

        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::WhereFilter {
                    field, op, value, ..
                } => {
                    assert_eq!(field, "age");
                    assert_eq!(*op, BinOp::GtEq);
                    assert!(matches!(value.as_ref(), Expr::Int(18)));
                }
                other => panic!("expected where filter, got {:?}", other),
            },
            other => panic!("expected let statement, got {:?}", other),
        }
    }

    #[test]
    fn parses_query_pipe_chain_expression() {
        let program = parse_program("users >> keep where active >> sort by name >> take 2");
        let spanned = program.statements.first().expect("expected one statement");

        match &spanned.stmt {
            Stmt::Expression(Expr::PipeChain { steps, .. }) => {
                assert_eq!(steps.len(), 3);
                assert!(matches!(steps[0], PipeStep::Keep(_)));
                assert!(matches!(steps[1], PipeStep::Sort(Some(ref field)) if field == "name"));
                assert!(matches!(steps[2], PipeStep::Take(_)));
            }
            other => panic!("expected pipe chain expression, got {:?}", other),
        }
    }

    #[test]
    fn parses_prompt_definition_statement() {
        let program = parse_program(
            r#"
            prompt summarize(text) {
                system: "You are concise"
                user: "Summarize: {text}"
                returns: "summary"
            }
            "#,
        );

        match &program.statements[0].stmt {
            Stmt::PromptDef {
                name,
                params,
                system,
                user_template,
                returns,
            } => {
                assert_eq!(name, "summarize");
                assert_eq!(params.len(), 1);
                assert_eq!(system, "You are concise");
                assert_eq!(user_template, "Summarize: {text}");
                assert_eq!(returns.as_deref(), Some("summary"));
            }
            other => panic!("expected prompt definition, got {:?}", other),
        }
    }

    #[test]
    fn parses_agent_definition_statement() {
        let program = parse_program(
            r#"
            agent researcher(topic) {
                tools: ["search", "read"]
                goal: "Research {topic}"
                max_steps: 5
            }
            "#,
        );

        match &program.statements[0].stmt {
            Stmt::AgentDef {
                name,
                params,
                tools,
                goal,
                max_steps,
            } => {
                assert_eq!(name, "researcher");
                assert_eq!(params.len(), 1);
                assert_eq!(tools, &vec!["search".to_string(), "read".to_string()]);
                assert_eq!(goal, "Research {topic}");
                assert_eq!(*max_steps, 5);
            }
            other => panic!("expected agent definition, got {:?}", other),
        }
    }

    #[test]
    fn parses_type_builtin_call_at_statement_start() {
        let program = parse_program("type(42)");

        match &program.statements[0].stmt {
            Stmt::Expression(Expr::Call { function, args }) => {
                assert!(matches!(function.as_ref(), Expr::Ident(name) if name == "type"));
                assert!(matches!(args.as_slice(), [Expr::Int(42)]));
            }
            other => panic!("expected type() call expression, got {:?}", other),
        }
    }

    #[test]
    fn still_parses_type_definitions() {
        let program = parse_program("type Color = Red | Blue");

        match &program.statements[0].stmt {
            Stmt::TypeDef { name, variants } => {
                assert_eq!(name, "Color");
                assert_eq!(variants.len(), 2);
            }
            other => panic!("expected type definition, got {:?}", other),
        }
    }

    // ========== 8B.1: Generic Type Parameters ==========

    #[test]
    fn parse_generic_function_single_param() {
        let program = parse_program("fn identity<T>(x: T) -> T { return x }");
        match &program.statements[0].stmt {
            Stmt::FnDef {
                name,
                type_params,
                params,
                ..
            } => {
                assert_eq!(name, "identity");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(params.len(), 1);
            }
            other => panic!("expected FnDef, got {:?}", other),
        }
    }

    #[test]
    fn parse_generic_function_multiple_params() {
        let program = parse_program("fn map<T, U>(arr: [T], b: U) -> [U] { return arr }");
        match &program.statements[0].stmt {
            Stmt::FnDef {
                name, type_params, ..
            } => {
                assert_eq!(name, "map");
                assert_eq!(type_params, &vec!["T".to_string(), "U".to_string()]);
            }
            other => panic!("expected FnDef, got {:?}", other),
        }
    }

    #[test]
    fn parse_non_generic_function_has_empty_type_params() {
        let program = parse_program("fn add(a: Int, b: Int) { return a + b }");
        match &program.statements[0].stmt {
            Stmt::FnDef { type_params, .. } => {
                assert!(type_params.is_empty());
            }
            other => panic!("expected FnDef, got {:?}", other),
        }
    }

    #[test]
    fn parse_generic_struct() {
        let program = parse_program("struct Pair<T> {\n  first: T\n  second: T\n}");
        match &program.statements[0].stmt {
            Stmt::StructDef {
                name,
                type_params,
                fields,
                ..
            } => {
                assert_eq!(name, "Pair");
                assert_eq!(type_params, &vec!["T".to_string()]);
                assert_eq!(fields.len(), 2);
            }
            other => panic!("expected StructDef, got {:?}", other),
        }
    }

    #[test]
    fn parse_non_generic_struct_has_empty_type_params() {
        let program = parse_program("struct Point {\n  x: Int\n  y: Int\n}");
        match &program.statements[0].stmt {
            Stmt::StructDef { type_params, .. } => {
                assert!(type_params.is_empty());
            }
            other => panic!("expected StructDef, got {:?}", other),
        }
    }

    #[test]
    fn parses_tuple_literal() {
        let program = parse_program("let t = (1, 2, 3)");
        let spanned = program.statements.first().unwrap();
        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::Tuple(items) => assert_eq!(items.len(), 3),
                other => panic!("expected Tuple, got {:?}", other),
            },
            other => panic!("expected Let, got {:?}", other),
        }
    }

    #[test]
    fn parses_single_element_tuple_with_trailing_comma() {
        let program = parse_program("let t = (42,)");
        let spanned = program.statements.first().unwrap();
        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::Tuple(items) => {
                    assert_eq!(items.len(), 1);
                    match &items[0] {
                        Expr::Int(n) => assert_eq!(*n, 42),
                        other => panic!("expected Int, got {:?}", other),
                    }
                }
                other => panic!("expected Tuple, got {:?}", other),
            },
            other => panic!("expected Let, got {:?}", other),
        }
    }

    #[test]
    fn parses_grouping_not_tuple() {
        let program = parse_program("let x = (42)");
        let spanned = program.statements.first().unwrap();
        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::Int(n) => assert_eq!(*n, 42),
                other => panic!("expected Int (grouping), got {:?}", other),
            },
            other => panic!("expected Let, got {:?}", other),
        }
    }

    #[test]
    fn parses_nested_tuple() {
        let program = parse_program("let t = ((1, 2), 3)");
        let spanned = program.statements.first().unwrap();
        match &spanned.stmt {
            Stmt::Let { value, .. } => match value {
                Expr::Tuple(items) => {
                    assert_eq!(items.len(), 2);
                    assert!(matches!(&items[0], Expr::Tuple(_)));
                    assert!(matches!(&items[1], Expr::Int(3)));
                }
                other => panic!("expected Tuple, got {:?}", other),
            },
            other => panic!("expected Let, got {:?}", other),
        }
    }

    #[test]
    fn parses_tuple_destructure_with_let() {
        let program = parse_program("let (a, b) = expr");
        let spanned = program.statements.first().unwrap();
        match &spanned.stmt {
            Stmt::Destructure { pattern, .. } => match pattern {
                DestructurePattern::Tuple(names) => {
                    assert_eq!(names, &["a", "b"]);
                }
                other => panic!("expected Tuple pattern, got {:?}", other),
            },
            other => panic!("expected Destructure, got {:?}", other),
        }
    }

    // ========== Type annotations ==========

    fn let_type(input: &str) -> TypeAnn {
        match &parse_program(input).statements[0].stmt {
            Stmt::Let {
                type_ann: Some(t), ..
            } => t.clone(),
            other => panic!("expected annotated let, got {:?}", other),
        }
    }

    #[test]
    fn parses_function_type_annotations() {
        assert_eq!(
            let_type("let f: fn(Int, String) -> Bool = g"),
            TypeAnn::Function(
                vec![
                    TypeAnn::Simple("Int".into()),
                    TypeAnn::Simple("String".into())
                ],
                Box::new(TypeAnn::Simple("Bool".into()))
            )
        );
        // No arrow: the result is unconstrained.
        assert_eq!(
            let_type("let f: fn() = g"),
            TypeAnn::Function(vec![], Box::new(TypeAnn::Simple("Any".into())))
        );
        // Function types nest.
        assert!(matches!(
            let_type("let f: fn(fn(Int) -> Int) -> [Int] = g"),
            TypeAnn::Function(params, _) if matches!(params[0], TypeAnn::Function(..))
        ));
    }

    #[test]
    fn parses_tuple_and_nested_generic_annotations() {
        assert_eq!(
            let_type("let t: (Int, String) = x"),
            TypeAnn::Tuple(vec![
                TypeAnn::Simple("Int".into()),
                TypeAnn::Simple("String".into())
            ])
        );
        assert_eq!(let_type("let t: (Int) = x"), TypeAnn::Simple("Int".into()));
        // `>>` closes two type argument lists.
        assert_eq!(
            let_type("let o: Option<Option<Int>> = x"),
            TypeAnn::Generic(
                "Option".into(),
                vec![TypeAnn::Generic(
                    "Option".into(),
                    vec![TypeAnn::Simple("Int".into())]
                )]
            )
        );
        assert!(crate::parser::parse_type_annotation("fn(Int) -> ").is_err());
        assert!(crate::parser::parse_type_annotation("[Int] extra").is_err());
    }

    // ========== Syntax index ==========

    fn indexed(input: &str) -> super::super::index::SyntaxIndex {
        let tokens = Lexer::new(input).tokenize().expect("lexes");
        let mut parser = Parser::with_index(tokens, input);
        parser.parse_program().expect("parses");
        parser.take_index().expect("index built")
    }

    fn roles(ix: &super::super::index::SyntaxIndex) -> Vec<(String, usize, usize, String)> {
        ix.occurrences
            .iter()
            .map(|o| {
                let role = match &o.role {
                    Role::Def(k) => format!("def:{:?}", k),
                    Role::Ref => "ref".into(),
                    Role::TypeRef => "type".into(),
                    Role::Field => "field".into(),
                };
                (o.name.clone(), o.span.start.line, o.span.start.col, role)
            })
            .collect()
    }

    #[test]
    fn index_records_names_with_roles_and_positions() {
        // Tests an edition 2026 form.
        let _edition =
            crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
        let ix = indexed("let total: Int = add(1, 2)\nsay total.value");
        // (`Int` is a keyword token: builtin type names are not indexed.)
        let expected: Vec<(String, usize, usize, String)> = vec![
            (
                "total".into(),
                1,
                5,
                "def:Variable { mutable: false }".into(),
            ),
            ("add".into(), 1, 18, "ref".into()),
            ("total".into(), 2, 5, "ref".into()),
            ("value".into(), 2, 11, "field".into()),
        ];
        assert_eq!(roles(&ix), expected);
        // `let` is visible only after its statement.
        assert!(ix.occurrences[0].visible_from > ix.occurrences[1].span.start);
    }

    #[test]
    fn index_records_desugared_names_once() {
        // Tests an edition 2026 form.
        let _edition =
            crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
        // `x += 1` is `x = x + 1` in the AST but one token in the source.
        let ix = indexed("let mut x = 1\nx += 1");
        assert_eq!(ix.occurrences.iter().filter(|o| o.name == "x").count(), 2);
        // `say` is a keyword, not a recorded reference.
        let ix = indexed("say 1");
        assert!(ix.occurrences.is_empty());
    }

    #[test]
    fn index_scopes_functions_lambdas_and_blocks() {
        let ix = indexed("fn f(a) {\n  let b = fn(c) { c }\n  return b(a)\n}");
        let param = ix
            .occurrences
            .iter()
            .find(|o| o.name == "a")
            .expect("param a");
        assert_eq!(ix.scopes[param.scope].kind, ScopeKind::Function);
        let lambda_param = ix
            .occurrences
            .iter()
            .find(|o| o.name == "c")
            .expect("param c");
        assert_eq!(ix.scopes[lambda_param.scope].kind, ScopeKind::Lambda);
        // The lambda's scope ends at its closing brace, on line 2.
        assert_eq!(ix.scopes[lambda_param.scope].end.line, 2);
    }

    #[test]
    fn index_places_interpolated_names_at_their_columns() {
        // Tests an edition 2026 form.
        let _edition =
            crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
        let ix = indexed("let who = 1\nsay \"a\\\"b {who}\"");
        let r = ix
            .occurrences
            .iter()
            .find(|o| o.name == "who" && matches!(o.role, Role::Ref))
            .expect("interpolated ref");
        // `say "a\"b {who}"`: the escape takes two source columns.
        assert_eq!((r.span.start.line, r.span.start.col), (2, 12));
    }

    #[test]
    fn index_marks_methods_fields_and_types() {
        let ix = indexed(
            "struct P { x: Int }\nimpl P { fn get(it) { return it.x } }\nlet p = P { x: 1 }",
        );
        let kinds: Vec<String> = ix
            .occurrences
            .iter()
            .map(|o| format!("{}:{:?}", o.name, o.role))
            .collect();
        assert!(kinds.contains(&"P:Def(Struct)".to_string()), "{:?}", kinds);
        assert!(kinds.contains(&"x:Def(Field { owner: \"P\" })".to_string()));
        assert!(kinds.contains(&"get:Def(Method { owner: \"P\" })".to_string()));
        assert!(kinds.iter().filter(|k| *k == "P:TypeRef").count() == 2);
        assert!(kinds.contains(&"x:Field".to_string()));
    }

    #[test]
    fn plain_parser_builds_no_index() {
        let tokens = Lexer::new("let a = 1").tokenize().expect("lexes");
        let mut parser = Parser::new(tokens);
        parser.parse_program().expect("parses");
        assert!(parser.take_index().is_none());
    }

    #[test]
    fn match_is_an_expression_with_guards_and_or_patterns() {
        let program = parse_program(
            "let size = match n {\n  0 => \"none\",\n  1 | 2 => \"few\",\n  x if x < 10 => \"some\",\n  -1 => \"neg\",\n  _ => \"many\",\n}",
        );
        let Stmt::Let {
            value: Expr::Block(body),
            ..
        } = &program.statements[0].stmt
        else {
            panic!("expected `let` of a block expression");
        };
        let Stmt::Match { arms, .. } = &body[0].stmt else {
            panic!("expected a match inside the block");
        };
        assert_eq!(arms.len(), 5);
        assert!(matches!(&arms[1].pattern, Pattern::Or(alts) if alts.len() == 2));
        assert!(arms[1].guard.is_none());
        assert!(matches!(&arms[2].pattern, Pattern::Binding(n) if n == "x"));
        assert!(matches!(
            &arms[2].guard,
            Some(Expr::BinOp { op: BinOp::Lt, .. })
        ));
        assert!(matches!(&arms[3].pattern, Pattern::Literal(Expr::Int(-1))));
        // Statement position is still a statement; nested or-patterns parse.
        let program =
            parse_program("match r {\n  Ok(Some(1 | 2)) => println(1)\n  _ => println(2)\n}");
        let Stmt::Match { arms, .. } = &program.statements[0].stmt else {
            panic!("expected a match statement");
        };
        assert_eq!(arms[0].pattern.binding_names(), Vec::<&str>::new());
        // A lambda arm body is a value, not a function definition.
        let program = parse_program("let f = match n { 0 => fn() { 1 }, _ => fn() { 2 } }");
        assert!(matches!(&program.statements[0].stmt, Stmt::Let { .. }));
    }

    #[test]
    fn or_pattern_alternatives_bind_the_same_names() {
        parse_program(
            "match s {\n  Rect(w, h) | Square(h, w) => println(w)\n  Red | Green => println(1)\n}",
        );
        let err = parse_err("match s {\n  Rect(w, h) | Square(w) => say w\n}");
        assert!(
            err.message.contains("must bind the same names")
                && err.message.contains("h, w")
                && err.message.contains("binds w"),
            "{}",
            err.message
        );
        assert_eq!((err.line, err.col), (2, 14));
        let err = parse_err("match v {\n  x | 1 => say x\n}");
        assert!(
            err.message.contains("another binds no names"),
            "{}",
            err.message
        );
    }

    #[test]
    fn index_records_later_or_alternatives_as_references() {
        let ix = indexed("match s {\n  A(w) | B(w) if w > 1 => w\n  _ => 0\n}");
        let kinds: Vec<String> = ix
            .occurrences
            .iter()
            .filter(|o| o.name == "w")
            .map(|o| format!("{:?}", o.role))
            .collect();
        assert_eq!(kinds, vec!["Def(PatternBinding)", "Ref", "Ref", "Ref"]);
    }

    // ---- contract and effect clauses (RFC 0009) ----

    fn parse_with_clauses(input: &str) -> Result<Program, ParseError> {
        let tokens = Lexer::new(input).tokenize().expect("lexing should succeed");
        Parser::new(tokens).accepting_clauses().parse_program()
    }

    fn clauses_of(input: &str) -> Clauses {
        let program = parse_with_clauses(input).expect("parsing should succeed");
        let Stmt::FnDef { clauses, .. } = &program.statements[0].stmt else {
            panic!("expected a function");
        };
        clauses.clone()
    }

    #[test]
    fn functions_carry_requires_ensures_and_uses() {
        let c = clauses_of(
            "fn withdraw(balance: Int, amount: Int) -> Int\n    requires amount > 0\n    requires amount <= balance\n    ensures result == balance - amount\n    uses none\n{\n    return balance - amount\n}",
        );
        assert_eq!(c.requires.len(), 2);
        assert_eq!(c.ensures.len(), 1);
        assert_eq!(c.uses, Some(vec![]));
        assert_eq!((c.requires[0].line, c.requires[0].col), (2, 5));
        assert_eq!(c.requires[1].line, 3);
        assert!(
            matches!(c.ensures[0].expr, Expr::BinOp { .. }),
            "{:?}",
            c.ensures[0].expr
        );

        // On one line, in any order, and with scoped effects.
        let c = clauses_of(
            "fn f(x) uses net(\"api.example.com\"), read, read(\"./data\") ensures result > 0 requires x > 0 { return x }",
        );
        assert_eq!((c.requires.len(), c.ensures.len()), (1, 1));
        let effects: Vec<(String, Option<String>)> = c
            .uses
            .expect("a uses clause")
            .into_iter()
            .map(|e| (e.name, e.scope))
            .collect();
        assert_eq!(
            effects,
            [
                ("net".to_string(), Some("api.example.com".to_string())),
                ("read".to_string(), None),
                ("read".to_string(), Some("./data".to_string())),
            ]
        );

        // No clause: nothing recorded, and `uses` absent is not `uses none`.
        let c = clauses_of("fn f() { }");
        assert!(c.is_empty());
        assert_eq!(c.uses, None);
    }

    #[test]
    fn clauses_apply_to_methods_and_async_functions() {
        let program = parse_with_clauses(
            "struct T { x: Int }\nimpl T {\n    fn get(it) -> Int\n        requires it.x > 0\n    {\n        return it.x\n    }\n}\nasync fn g() uses net { }",
        )
        .expect("parses");
        let Stmt::ImplBlock { methods, .. } = &program.statements[1].stmt else {
            panic!("expected an impl block: {:?}", program.statements[1].stmt);
        };
        let Stmt::FnDef { clauses, .. } = &methods[0].stmt else {
            panic!("expected a method");
        };
        assert_eq!(clauses.requires.len(), 1);
        let Stmt::FnDef {
            clauses, is_async, ..
        } = &program.statements[2].stmt
        else {
            panic!("expected a function");
        };
        assert!(*is_async);
        assert_eq!(clauses.uses.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn clause_words_stay_ordinary_names() {
        // Only the position between a signature and its body is a clause.
        let program = parse_program(
            "let requires = 1\nlet ensures = 2\nlet uses = [requires, ensures]\nlet none = 0\nfn old(result) { return result }\nprintln(old(uses))\nfn f(requires, uses) {\n    return requires + uses\n}",
        );
        assert_eq!(program.statements.len(), 7);
    }

    #[test]
    fn a_clause_condition_never_swallows_the_body_as_a_struct_literal() {
        let c = clauses_of("fn f(x) requires x == Limit { }");
        assert!(
            matches!(&c.requires[0].expr, Expr::BinOp { right, .. } if matches!(**right, Expr::Ident(_))),
            "{:?}",
            c.requires[0].expr
        );
        // The same holds for a member of an imported namespace.
        let program = parse_with_clauses(
            "import \"limits.fg\" as limits\nfn f(x) requires x == limits.Limit { }",
        )
        .expect("the brace is the body");
        let Stmt::FnDef { clauses, body, .. } = &program.statements[1].stmt else {
            panic!("expected a function");
        };
        assert_eq!((clauses.requires.len(), body.len()), (1, 0));
        // Outside a clause the same shape is still a struct literal.
        let program = parse_program("let v = Limit { }");
        let Stmt::Let { value, .. } = &program.statements[0].stmt else {
            panic!("expected a let");
        };
        assert!(matches!(value, Expr::StructInit { .. }));
    }

    #[test]
    fn malformed_clauses_are_syntax_errors() {
        for (source, expected) in [
            ("fn f() uses teleport { }", "unknown effect `teleport`"),
            ("fn f() uses { }", "expected an effect after `uses`"),
            (
                "fn f() uses none, net { }",
                "`uses none` cannot list other effects",
            ),
            (
                "fn f() uses net, none { }",
                "`uses none` cannot list other effects",
            ),
            ("fn f() uses net uses read { }", "at most one `uses` clause"),
            (
                "fn f() uses env(\"HOME\") { }",
                "effect `env` takes no scope argument",
            ),
            ("fn f(h) uses net(h) { }", "must be a string literal"),
            (
                "fn f() uses net, net { }",
                "the same effect is listed twice",
            ),
        ] {
            let err = parse_with_clauses(source).expect_err(source);
            assert!(err.message.contains(expected), "{source}: {}", err.message);
        }
        // Scoped and unscoped forms of one capability are different entries.
        assert!(parse_with_clauses("fn f() uses net, net(\"a.example\") { }").is_ok());
    }

    #[test]
    fn clauses_are_refused_where_code_is_run() {
        // Neither engine enforces clauses yet, and both parse with
        // `Parser::new`: a written contract is never silently ignored.
        for (source, word) in [
            ("fn f(x) requires x > 0 { }", "requires"),
            ("fn f(x)\n    ensures result > 0\n{ }", "ensures"),
            ("fn f() uses none { }", "uses"),
        ] {
            let tokens = Lexer::new(source).tokenize().expect("lexes");
            let err = Parser::new(tokens).parse_program().expect_err(source);
            assert!(
                err.message
                    .starts_with(&format!("`{word}` clauses are not enforced yet")),
                "{}",
                err.message
            );
            assert!(err.message.contains("\n  hint: "), "{}", err.message);
        }
    }
}
