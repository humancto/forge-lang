//! Contract and effect clauses on functions (RFC 0009):
//! `requires`, `ensures` and `uses` between a signature and its body.
//!
//! The syntax exists (`parser::Parser::parse_clauses`, `ast::Clauses`), but
//! neither engine enforces a clause yet. Until they do, a program that
//! writes one is refused when it is parsed for running: a contract that is
//! silently unchecked would be worse than no contract.

use crate::parser::ast::EFFECT_NAMES;

/// A clause was written, and this build does not enforce clauses.
pub fn not_enforced_yet(keyword: &str) -> String {
    format!(
        "`{keyword}` clauses are not enforced yet (RFC 0009 is in progress), so this program is not run\n  hint: remove the clause, or check the condition with assert(...) in the function body"
    )
}

/// A `uses` clause names something that is not a capability.
pub fn unknown_effect(name: &str) -> String {
    format!(
        "unknown effect `{}` in `uses` (effects: {})",
        name,
        effect_list()
    )
}

/// A `uses` clause has no effect name where one is required.
pub fn expected_effect() -> String {
    format!(
        "expected an effect after `uses` (effects: {})",
        effect_list()
    )
}

fn effect_list() -> String {
    let names: Vec<&str> = EFFECT_NAMES.iter().map(|(n, _)| *n).collect();
    format!("none, {}", names.join(", "))
}
