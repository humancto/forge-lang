//! Unit tests of the checker (the original gradual checker's tests, plus
//! inference, resolution and diagnostic-code tests).

use super::*;

fn check_source(source: &str, strict: bool) -> Vec<Diagnostic> {
    analyze(
        source,
        &CheckOptions {
            strict,
            edition: Some(Edition::E2026),
            ..CheckOptions::default()
        },
    )
    .expect("test source parses")
    .diagnostics
}

fn warnings_for(source: &str) -> Vec<Diagnostic> {
    check_source(source, false)
}

fn errors_for(source: &str) -> Vec<Diagnostic> {
    check_source(source, true)
}

#[test]
fn no_warnings_for_unannotated_code() {
    let w = warnings_for("let x = 42\nlet y = x + 1\nprintln(y)");
    assert!(w.is_empty());
}

#[test]
fn no_warnings_for_correct_annotations() {
    let w = warnings_for("let x: Int = 42");
    assert!(w.is_empty());
}

#[test]
fn warns_on_let_type_mismatch() {
    let w = warnings_for("let x: Int = \"hello\"");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("type mismatch"));
    assert!(w[0].message.contains("Int"));
    assert!(w[0].message.contains("String"));
    assert!(!w[0].is_error());
}

#[test]
fn strict_mode_produces_errors() {
    let w = errors_for("let x: Int = \"hello\"");
    assert_eq!(w.len(), 1);
    assert!(w[0].is_error());
}

#[test]
fn warns_on_return_type_mismatch() {
    let w = warnings_for("fn add(a: Int, b: Int) -> Int { return \"oops\" }");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("return type mismatch"));
}

#[test]
fn no_warning_for_correct_return() {
    let w = warnings_for("fn add(a: Int, b: Int) -> Int { return a + b }");
    assert!(w.is_empty());
}

#[test]
fn warns_on_arity_mismatch() {
    let w = warnings_for("fn add(a, b) { return a + b }\nadd(1, 2, 3)");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("expects 2"));
}

#[test]
fn warns_on_argument_type_mismatch() {
    let w = warnings_for("fn double(x: Int) -> Int { return x * 2 }\ndouble(\"hello\")");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("argument 1"));
    assert!(w[0].message.contains("expected Int"));
    assert!(w[0].message.contains("got String"));
}

#[test]
fn no_warning_for_correct_args() {
    let w = warnings_for("fn double(x: Int) -> Int { return x * 2 }\ndouble(5)");
    assert!(w.is_empty());
}

#[test]
fn infers_string_concatenation() {
    let w = warnings_for("let x: Int = \"a\" + \"b\"");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("String"));
}

#[test]
fn infers_float_promotion() {
    // 1 + 2.5 is a Float. Int widens to Float, but a Float is not an Int.
    assert!(warnings_for("let x: Float = 1 + 2").is_empty());
    let w = warnings_for("let x: Int = 1 + 2.5");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].code, Code::TypeMismatch);
}

#[test]
fn infers_comparison_as_bool() {
    let w = warnings_for("let x: Int = 5 > 3");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Bool"));
}

#[test]
fn infers_array_type() {
    let w = warnings_for("let x: Int = [1, 2, 3]");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("[Int]"));
}

#[test]
fn infers_object_type() {
    let w = warnings_for("let x: Int = { name: \"Odin\" }");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Object"));
}

#[test]
fn assignment_type_check() {
    let w = warnings_for("let mut x: Int = 5\nx = \"hello\"");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("type mismatch"));
}

#[test]
fn unannotated_code_no_errors_strict() {
    let w = errors_for("let x = 42\nlet y = \"hello\"");
    assert!(w.is_empty());
}

#[test]
fn builtin_return_types_known() {
    let w = warnings_for("let x: String = len([1,2,3])");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Int"));
}

#[test]
fn string_interp_inferred_as_string() {
    let w = warnings_for("let name = \"world\"\nlet x: Int = \"hello {name}\"");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("String"));
}

#[test]
fn negation_preserves_type() {
    let w = warnings_for("let x: String = -5");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Int"));
}

#[test]
fn not_always_bool() {
    let w = warnings_for("let x: Int = !true");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Bool"));
}

#[test]
fn lambda_body_checked() {
    let w = warnings_for(
        "fn takes_int(x: Int) -> Int { return x }\nlet f = fn() { takes_int(\"bad\") }",
    );
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("argument 1"));
}

#[test]
fn multiple_errors() {
    let w =
        warnings_for("let x: Int = \"hello\"\nlet y: String = 42\nfn f(a, b) { return a }\nf(1)");
    assert_eq!(w.len(), 3);
}

#[test]
fn interface_satisfaction_pass() {
    let w = warnings_for(
        "interface Printable { fn display() -> String }\nstruct User { name: String, display: String }\nfn show(p: Printable) { println(p) }\nlet u = User { name: \"Alice\", display: \"Alice\" }\nshow(u)",
    );
    // User has 'display' field, satisfies Printable — no warning
    let interface_warnings: Vec<_> = w.iter().filter(|w| w.message.contains("satisfy")).collect();
    assert!(interface_warnings.is_empty());
}

#[test]
fn interface_satisfaction_fail() {
    let w = warnings_for(
        "interface Serializable { fn serialize() -> String }\nstruct Point { x: Int, y: Int }\nfn save(s: Serializable) { println(s) }\nlet p = Point { x: 1, y: 2 }\nsave(p)",
    );
    let interface_warnings: Vec<_> = w.iter().filter(|w| w.message.contains("satisfy")).collect();
    assert!(!interface_warnings.is_empty());
    assert!(interface_warnings[0].message.contains("serialize"));
}

#[test]
fn interface_impl_block_satisfaction() {
    let w = warnings_for(
        "interface Printable { fn display() -> String }\nstruct User { name: String }\nimpl User { fn display() -> String { return \"User\" } }\nfn show(p: Printable) { println(p) }\nlet u = User { name: \"Alice\" }\nshow(u)",
    );
    let interface_warnings: Vec<_> = w
        .iter()
        .filter(|w| {
            w.message.contains("satisfy")
                || w.message.contains("parameter")
                || w.message.contains("returns")
        })
        .collect();
    assert!(
        interface_warnings.is_empty(),
        "impl block method should satisfy interface: {:?}",
        interface_warnings
    );
}

#[test]
fn interface_wrong_param_count() {
    let w = warnings_for(
        "interface Hasher { fn hash(data: String) -> Int }\nstruct MyHash { x: Int }\nimpl MyHash { fn hash() -> Int { return 0 } }\nfn do_hash(h: Hasher) { println(h) }\nlet m = MyHash { x: 1 }\ndo_hash(m)",
    );
    let param_warnings: Vec<_> = w
        .iter()
        .filter(|w| w.message.contains("parameter"))
        .collect();
    assert!(
        !param_warnings.is_empty(),
        "wrong param count should warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn interface_wrong_return_type() {
    let w = warnings_for(
        "interface Stringer { fn to_str() -> String }\nstruct Num { val: Int }\nimpl Num { fn to_str() -> Int { return 0 } }\nfn stringify(s: Stringer) { println(s) }\nlet n = Num { val: 1 }\nstringify(n)",
    );
    let ret_warnings: Vec<_> = w.iter().filter(|w| w.message.contains("returns")).collect();
    assert!(
        !ret_warnings.is_empty(),
        "wrong return type should warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn interface_multi_method() {
    let w = warnings_for(
        "interface ReadWrite { fn read() -> String\nfn write(data: String) }\nstruct File { path: String }\nfn process(rw: ReadWrite) { println(rw) }\nlet f = File { path: \"test\" }\nprocess(f)",
    );
    let missing_warnings: Vec<_> = w.iter().filter(|w| w.message.contains("missing")).collect();
    assert!(
        missing_warnings.len() >= 2,
        "should warn about both missing methods: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// V3 finding 6: a value declared with an interface type satisfies that
// interface, and any interface whose methods it has.
const IFACE_PRELUDE: &str = "interface Shape { fn area() -> Int }\ninterface Named { fn name() -> String }\ninterface Both {\n  fn area() -> Int\n  fn name() -> String\n}\ninterface Loose { fn area() }\ninterface Wide { fn area(scale: Int) -> Int }\ninterface Stringy { fn area() -> String }\nfn inner(x: Shape) -> Int { return x.area() }\n";

#[test]
fn interface_value_satisfies_its_interface() {
    for body in [
        "fn outer(x: Shape) -> Int { return inner(x) }",
        "fn outer(x: Both) -> Int { return inner(x) }",
        // An unannotated return is unknown: it may be an Int.
        "fn outer(x: Loose) -> Int { return inner(x) }",
        "fn outer(xs: [Shape]) -> [Shape] { return xs }",
        "fn outer(xs: [Both]) -> [Shape] { return xs }",
        "fn outer(x: Shape) -> ?Shape { return x }",
    ] {
        let src = format!("{}{}", IFACE_PRELUDE, body);
        for edition in [Edition::E2026, Edition::E2027] {
            let d = check_in(&src, false, edition);
            assert!(
                d.is_empty(),
                "{:?} in {:?}: {:?}",
                body,
                edition,
                d.iter().map(|w| &w.message).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn interface_value_missing_methods_is_t0012() {
    for (body, needle) in [
        (
            "fn outer(x: Named) -> Int { return inner(x) }",
            "missing 'area'",
        ),
        ("fn outer(x: Wide) -> Int { return inner(x) }", "parameter"),
        (
            "fn outer(x: Stringy) -> Int { return inner(x) }",
            "returns String",
        ),
        (
            "fn outer(xs: [Named]) -> [Shape] { return xs }",
            "missing 'area'",
        ),
    ] {
        let src = format!("{}{}", IFACE_PRELUDE, body);
        let d = check_in(&src, false, Edition::E2027);
        assert!(
            d.iter().any(|w| w.code == Code::InterfaceNotSatisfied
                && w.is_error()
                && w.message.contains(needle)),
            "{:?}: {:?}",
            body,
            d.iter().map(|w| &w.message).collect::<Vec<_>>()
        );
    }
}

// ========== M3.3: Option<T> Type Checking ==========

#[test]
fn option_type_annotation_accepts_none() {
    let w = warnings_for("let x: ?Int = None");
    assert!(w.is_empty(), "None should be valid for ?Int");
}

#[test]
fn option_type_annotation_accepts_some() {
    let w = warnings_for("let x: ?Int = Some(42)");
    assert!(w.is_empty(), "Some(42) should be valid for ?Int");
}

#[test]
fn non_optional_rejects_none() {
    let w = warnings_for("let x: Int = None");
    assert!(!w.is_empty(), "None should not be valid for bare Int");
}

#[test]
fn some_inferred_as_option_type() {
    let w = warnings_for("let x: Int = Some(42)");
    assert!(!w.is_empty(), "Some(42) is Option, not Int");
    assert!(w[0].message.contains("Option") || w[0].message.contains("?"));
}

// ========== 8A.1: Return Type Inference ==========

#[test]
fn infers_return_type_from_explicit_return() {
    // add() returns Int (inferred), so assigning to String should warn
    let w = warnings_for("fn add(a: Int, b: Int) { return a + b }\nlet x: String = add(1, 2)");
    assert_eq!(w.len(), 1);
    assert!(
        w[0].message.contains("Int"),
        "expected Int mismatch, got: {}",
        w[0].message
    );
}

#[test]
fn inferred_return_type_no_false_positive() {
    // add() returns Int (inferred), assigned to Int — no warning
    let w = warnings_for("fn add(a: Int, b: Int) { return a + b }\nlet x: Int = add(1, 2)");
    assert!(
        w.is_empty(),
        "should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn infers_string_return_type() {
    let w = warnings_for(
        "fn greet(name: String) { return \"hello \" + name }\nlet x: Int = greet(\"world\")",
    );
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("String"));
}

#[test]
fn infers_null_for_no_return() {
    // Function with no return statements returns Null
    let w = warnings_for("fn noop() { let x = 1 }\nlet y: Int = noop()");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Null"));
}

#[test]
fn infers_from_multiple_consistent_returns() {
    let w = warnings_for(
        "fn abs_val(x: Int) {\n  if x > 0 { return x }\n  return 0 - x\n}\nlet y: String = abs_val(5)",
    );
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Int"));
}

#[test]
fn mixed_int_float_promotes_to_float() {
    let w = warnings_for(
        "fn mixed(x: Int) {\n  if x > 0 { return x }\n  return 1.5\n}\nlet y: String = mixed(5)",
    );
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Float"));
}

#[test]
fn incompatible_returns_stay_unknown() {
    // Int and String returns → Unknown, so no warning on caller
    let w = warnings_for(
        "fn weird(x: Int) {\n  if x > 0 { return x }\n  return \"negative\"\n}\nlet y: String = weird(5)",
    );
    // Unknown return type — no mismatch warning for caller
    assert!(w.is_empty());
}

#[test]
fn implicit_last_expression_inferred() {
    // Last expression is the return value
    let w = warnings_for("fn double(x: Int) { x * 2 }\nlet y: String = double(5)");
    assert_eq!(w.len(), 1);
    assert!(w[0].message.contains("Int"));
}

#[test]
fn forward_call_inference_works() {
    // caller defined before callee — pass 1.5 runs on all functions
    let w = warnings_for("fn caller() { return callee(5) }\nfn callee(x: Int) { return x * 2 }");
    // callee's return type is inferred as Int, so caller's return is also Int
    // No warnings expected (no type annotations to conflict)
    assert!(w.is_empty());
}

// ========== 8A.2: Flow-Sensitive Type Narrowing ==========

#[test]
fn narrowing_not_null_unwraps_option() {
    // x is ?String, but after `x != null` check it should be String
    let w = warnings_for("fn f(x: ?String) {\n  if x != null {\n    let y: String = x\n  }\n}");
    assert!(
        w.is_empty(),
        "should not warn when Option narrowed to inner type: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_eq_null_narrows_to_null() {
    // In the then-branch of `x == null`, x is Null
    // In the else-branch, x should be non-null (String)
    let w = warnings_for(
        "fn f(x: ?String) {\n  if x == null {\n    let y: Null = x\n  } else {\n    let z: String = x\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "should narrow to Null in then, String in else: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_does_not_leak_scope() {
    // After the if-block (no early return), narrowing should not persist
    let w = warnings_for(
        "fn f(x: ?String) {\n  if x != null {\n    let y: String = x\n  }\n  let z: String = x\n}",
    );
    // The `let z: String = x` should warn because x is still ?String outside the if
    assert_eq!(
        w.len(),
        1,
        "narrowing should not leak: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_negation() {
    // !(x == null) is the same as x != null
    let w = warnings_for("fn f(x: ?String) {\n  if !(x == null) {\n    let y: String = x\n  }\n}");
    assert!(
        w.is_empty(),
        "negation should invert narrowing: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_and_chain() {
    // x != null && y != null should narrow both
    let w = warnings_for(
        "fn f(x: ?String, y: ?Int) {\n  if x != null && y != null {\n    let a: String = x\n    let b: Int = y\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "AND chain should narrow both vars: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_is_some() {
    let w = warnings_for("fn f(x: ?String) {\n  if is_some(x) {\n    let y: String = x\n  }\n}");
    assert!(
        w.is_empty(),
        "is_some should narrow Option: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_is_ok() {
    let w =
        warnings_for("fn f(x: Result<Int, String>) {\n  if is_ok(x) {\n    let y: Int = x\n  }\n}");
    assert!(
        w.is_empty(),
        "is_ok should narrow Result to Ok type: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_early_return() {
    // if x == null { return } → x is non-null after the if
    let w = warnings_for("fn f(x: ?String) {\n  if x == null { return }\n  let y: String = x\n}");
    assert!(
        w.is_empty(),
        "early return should narrow after if: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_unknown_not_narrowed() {
    // Unknown types should stay Unknown (no narrowing)
    let w = warnings_for("fn f(x) {\n  if x != null {\n    let y: String = x\n  }\n}");
    // x is Unknown (no annotation), narrowing Unknown stays Unknown,
    // and Unknown is compatible with anything — no warning
    assert!(w.is_empty());
}

// V3 finding 18: the right operand of `||` / `&&` sees the left one's
// null test.
#[test]
fn narrowing_or_right_operand_after_eq_null() {
    let src = "fn lowest(xs: [Int]) {\n  let mut lo = null\n  for v in xs {\n    if lo == null || v < lo {\n      lo = v\n    }\n  }\n  return lo\n}";
    let w = warnings_for(src);
    assert!(
        w.is_empty(),
        "`lo == null || v < lo` is guarded: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_and_right_operand_after_not_null() {
    let w = warnings_for("fn f(x: ?Int) -> Bool {\n  return x != null && x > 3\n}");
    assert!(
        w.is_empty(),
        "`x != null && x > 3` is guarded: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_false_or_proves_both_negations() {
    // `if best == null || v < best { return v }`: afterwards best is set.
    for src in [
        "fn f(best: ?Int, v: Int) -> Int {\n  if best == null || v < best {\n    return v\n  }\n  return best\n}",
        "fn f(best: ?Int, v: Int) -> Int {\n  if best == null || v < best {\n    return v\n  } else {\n    return best\n  }\n}",
        "fn f(best: ?Int) -> Int {\n  if !(best != null) { return 0 }\n  return best\n}",
    ] {
        let w = warnings_for(src);
        assert!(
            w.is_empty(),
            "{:?}: {:?}",
            src,
            w.iter().map(|w| &w.message).collect::<Vec<_>>()
        );
    }
}

#[test]
fn narrowing_false_and_proves_nothing() {
    // The else of `x != null && y != null` knows neither is null nor set:
    // `x` stays `?Int` (it used to become Null: `x + 1` there was a false
    // certain error, and this assignment passed).
    let src = "fn f(x: ?Int, y: ?Int) -> Int {\n  if x != null && y != null {\n    return x + y\n  } else {\n    let z: Null = x\n    return 0\n  }\n}";
    let w = warnings_for(src);
    assert!(
        w.len() == 1 && w[0].message.contains("type mismatch"),
        "{:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
    let src = "fn f(x: ?Int, y: ?Int) -> Int {\n  if x != null && y != null {\n    return 0\n  }\n  return x\n}";
    let w = warnings_for(src);
    assert!(
        w.iter().any(|w| w.message.contains("return type mismatch")),
        "{:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowing_operands_stay_sound() {
    // `x == null && x > 3`, `x != null || x > 3`: x is null there, a
    // certain run-time error.
    for src in [
        "fn f(x: ?Int) -> Bool {\n  return x == null && x > 3\n}",
        "fn f(x: ?Int) -> Bool {\n  return x != null || x > 3\n}",
    ] {
        let w = warnings_for(src);
        assert!(
            w.iter()
                .any(|w| w.message.contains("cannot be applied to Null")),
            "{:?}",
            w.iter().map(|w| &w.message).collect::<Vec<_>>()
        );
    }
    // The wrong test, or a test of another variable, guards nothing; and
    // the narrowing ends with the expression.
    for src in [
        "fn f(x: ?Int, y: ?Int) -> Bool {\n  return y != null && x > 3\n}",
        // `!(a && b)` false says nothing about a or b alone.
        "fn f(x: ?Int, y: ?Int) -> Bool {\n  return (x == null && y == null) || x > 3\n}",
        "fn f(x: ?Int) -> Bool {\n  let a = x != null && x > 3\n  return x > 3\n}",
    ] {
        let w = warnings_for(src);
        assert!(
            w.iter().any(|w| w.code == Code::OptionMisuse),
            "expected T0014 for {:?}, got {:?}",
            src,
            w.iter().map(|w| &w.message).collect::<Vec<_>>()
        );
    }
}

#[test]
fn match_some_constructor_narrows() {
    // Match with Some(...) constructor pattern should narrow Option to inner type
    let w = warnings_for(
        "fn f(x: ?String) {\n  match x {\n    Some(v) => { let y: String = x }\n    _ => {}\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "Some constructor should narrow Option: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn match_ok_constructor_narrows() {
    let w = warnings_for(
        "fn f(x: Result<Int, String>) {\n  match x {\n    Ok(v) => { let y: Int = x }\n    Err(e) => { let z: String = x }\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "Ok/Err constructors should narrow Result: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// ========== 8A.3: Exhaustive Match Checking ==========

#[test]
fn exhaustive_option_missing_none() {
    let w = warnings_for("fn f(x: ?String) {\n  match x {\n    Some(v) => { println(v) }\n  }\n}");
    assert_eq!(
        w.len(),
        1,
        "should warn about missing None: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
    assert!(
        w[0].message.contains("None"),
        "warning should mention None: {}",
        w[0].message
    );
}

#[test]
fn exhaustive_option_complete() {
    let w = warnings_for(
        "fn f(x: ?String) {\n  match x {\n    Some(v) => { println(v) }\n    _ => { println(\"none\") }\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "complete Option match should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn exhaustive_result_missing_err() {
    let w = warnings_for(
        "fn f(x: Result<Int, String>) {\n  match x {\n    Ok(v) => { println(v) }\n  }\n}",
    );
    assert_eq!(
        w.len(),
        1,
        "should warn about missing Err: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
    assert!(
        w[0].message.contains("Err"),
        "warning should mention Err: {}",
        w[0].message
    );
}

#[test]
fn exhaustive_result_complete() {
    let w = warnings_for(
        "fn f(x: Result<Int, String>) {\n  match x {\n    Ok(v) => { println(v) }\n    Err(e) => { println(e) }\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "complete Result match should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn exhaustive_bool_missing_false() {
    let w = warnings_for("fn f(x: Bool) {\n  match x {\n    true => { println(\"yes\") }\n  }\n}");
    assert_eq!(
        w.len(),
        1,
        "should warn about missing false: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
    assert!(
        w[0].message.contains("false"),
        "warning should mention false: {}",
        w[0].message
    );
}

#[test]
fn exhaustive_wildcard_covers_all() {
    let w = warnings_for(
        "fn f(x: Result<Int, String>) {\n  match x {\n    _ => { println(\"catch all\") }\n  }\n}",
    );
    assert!(
        w.is_empty(),
        "wildcard should make match exhaustive: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn exhaustive_binding_covers_all() {
    let w = warnings_for("fn f(x: ?String) {\n  match x {\n    v => { println(v) }\n  }\n}");
    assert!(
        w.is_empty(),
        "binding should make match exhaustive: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn exhaustive_unknown_no_warning() {
    // Unknown type — can't check exhaustiveness
    let w = warnings_for("fn f(x) {\n  match x {\n    1 => { println(\"one\") }\n  }\n}");
    assert!(
        w.is_empty(),
        "unknown type should not trigger exhaustiveness: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn exhaustive_int_no_warning() {
    // Int — can't check exhaustiveness
    let w = warnings_for("fn f(x: Int) {\n  match x {\n    1 => { println(\"one\") }\n  }\n}");
    assert!(
        w.is_empty(),
        "Int should not trigger exhaustiveness: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// ========== 8B.2: Generic Type Resolution ==========

#[test]
fn generic_identity_resolves_return_type() {
    // fn identity<T>(x: T) -> T: called with Int → return Int
    let w = warnings_for("fn identity<T>(x: T) -> T { return x }\nlet y: String = identity(42)");
    assert_eq!(
        w.len(),
        1,
        "should warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
    assert!(
        w[0].message.contains("Int"),
        "return type should resolve to Int: {}",
        w[0].message
    );
}

#[test]
fn generic_identity_no_false_positive() {
    let w = warnings_for("fn identity<T>(x: T) -> T { return x }\nlet y: Int = identity(42)");
    assert!(
        w.is_empty(),
        "should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn generic_two_params_resolves() {
    // fn first<T, U>(a: T, b: U) -> T: called with (Int, String) → return Int
    let w = warnings_for(
        "fn first<T, U>(a: T, b: U) -> T { return a }\nlet y: String = first(42, \"hi\")",
    );
    assert_eq!(w.len(), 1);
    assert!(
        w[0].message.contains("Int"),
        "T should resolve to Int: {}",
        w[0].message
    );
}

#[test]
fn generic_array_return_resolves() {
    // fn wrap<T>(x: T) -> [T]: called with Int → return [Int]
    let w = warnings_for("fn wrap<T>(x: T) -> [T] { return [x] }\nlet y: String = wrap(42)");
    assert_eq!(w.len(), 1);
    assert!(
        w[0].message.contains("[Int]"),
        "return should be [Int]: {}",
        w[0].message
    );
}

#[test]
fn non_generic_unchanged() {
    // Non-generic function behavior unchanged
    let w = warnings_for("fn add(a: Int, b: Int) -> Int { return a + b }\nlet y: Int = add(1, 2)");
    assert!(w.is_empty());
}

// ========== 8B.3: Generic Struct Definitions ==========

#[test]
fn generic_struct_stores_type_params() {
    // Generic struct should parse and type-check without errors
    let w = warnings_for("struct Pair<T> {\n  first: T\n  second: T\n}");
    assert!(
        w.is_empty(),
        "generic struct def should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn non_generic_struct_still_works() {
    let w = warnings_for("struct Point {\n  x: Int\n  y: Int\n}");
    assert!(w.is_empty());
}

#[test]
fn generic_struct_with_multiple_type_params() {
    let w = warnings_for("struct Either<L, R> {\n  left: L\n  right: R\n}");
    assert!(w.is_empty());
}

// ========== 8C.1: Union Types ==========

#[test]
fn union_type_accepts_member() {
    let w = warnings_for("type StringOrInt = String | Int\nlet x: StringOrInt = 42");
    assert!(
        w.is_empty(),
        "Int should be assignable to String|Int: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn union_type_accepts_other_member() {
    let w = warnings_for("type StringOrInt = String | Int\nlet x: StringOrInt = \"hello\"");
    assert!(
        w.is_empty(),
        "String should be assignable to String|Int: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn union_type_rejects_non_member() {
    let w = warnings_for("type StringOrInt = String | Int\nlet x: StringOrInt = true");
    assert_eq!(
        w.len(),
        1,
        "Bool should not be assignable to String|Int: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn union_type_nullable() {
    let w = warnings_for("type Nullable = String | Null\nlet x: Nullable = null");
    assert!(
        w.is_empty(),
        "null should be assignable to String|Null: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn single_variant_alias() {
    // type ID = Int — simple alias
    let w = warnings_for("type ID = Int\nlet x: ID = 42");
    assert!(
        w.is_empty(),
        "Int should be assignable to ID alias: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn single_variant_alias_rejects_wrong_type() {
    let w = warnings_for("type ID = Int\nlet x: ID = \"hello\"");
    assert_eq!(
        w.len(),
        1,
        "String should not be assignable to Int alias: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// ========== 8C.3: Typed Collection Literals ==========

#[test]
fn typed_array_correct_elements() {
    let w = warnings_for("let xs: [Int] = [1, 2, 3]");
    assert!(
        w.is_empty(),
        "should not warn for correct array type: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn typed_array_wrong_elements() {
    let w = warnings_for("let xs: [Int] = [\"a\", \"b\"]");
    assert_eq!(
        w.len(),
        1,
        "should warn for wrong element type: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn typed_array_string_elements() {
    let w = warnings_for("let xs: [String] = [\"a\", \"b\"]");
    assert!(w.is_empty());
}

#[test]
fn typed_array_empty_compatible() {
    let w = warnings_for("let xs: [Int] = []");
    assert!(
        w.is_empty(),
        "empty array should be compatible with any typed array: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// ========== Option<T> Enforcement ==========

#[test]
fn unwrap_returns_inner_type() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y: Int = unwrap(x)");
    assert!(
        w.is_empty(),
        "unwrap(?Int) should return Int: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn unwrap_mismatch_warns() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y: String = unwrap(x)");
    assert!(!w.is_empty(), "unwrap(?Int) assigned to String should warn");
}

#[test]
fn unwrap_or_returns_inner_type() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y: Int = unwrap_or(x, 0)");
    assert!(
        w.is_empty(),
        "unwrap_or(?Int, 0) should return Int: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn unwrap_or_fallback_type_mismatch_warns() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y = unwrap_or(x, \"hello\")");
    assert!(
        !w.is_empty(),
        "unwrap_or(?Int, String) should warn about incompatible fallback"
    );
    assert!(w[0].message.contains("incompatible"));
}

#[test]
fn option_in_arithmetic_warns() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y = x + 1");
    assert!(!w.is_empty(), "Option in arithmetic should warn");
    assert!(w[0].message.contains("Option"));
}

#[test]
fn option_in_equality_no_warn() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y = x == null");
    assert!(
        w.is_empty(),
        "Option in == should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn option_in_not_equal_no_warn() {
    let w = warnings_for("let x: ?Int = Some(42)\nlet y = x != None");
    assert!(
        w.is_empty(),
        "Option in != should not warn: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn reassign_none_to_non_option_warns() {
    let w = warnings_for("let mut x: Int = 5\nx = None");
    assert!(!w.is_empty(), "assigning None to Int variable should warn");
}

#[test]
fn reassign_none_to_option_ok() {
    let w = warnings_for("let mut x: ?Int = Some(5)\nx = None");
    assert!(
        w.is_empty(),
        "assigning None to ?Int should be fine: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn option_generic_syntax_parses() {
    let w = warnings_for("let x: Option<Int> = Some(42)");
    assert!(
        w.is_empty(),
        "Option<Int> syntax should work: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

#[test]
fn narrowed_option_no_arithmetic_warn() {
    let w = warnings_for("fn f(x: ?Int) {\n  if is_some(x) {\n    let y = x + 1\n  }\n}");
    assert!(
        w.is_empty(),
        "narrowed Option should not warn in arithmetic: {:?}",
        w.iter().map(|w| &w.message).collect::<Vec<_>>()
    );
}

// ========== Diagnostic codes, spans and fixes ==========

fn codes(source: &str) -> Vec<Code> {
    warnings_for(source).iter().map(|d| d.code).collect()
}

fn analysis(source: &str) -> Analysis {
    analyze(source, &CheckOptions::default()).expect("test source parses")
}

#[test]
fn unknown_name_has_precise_span_and_fix() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let w = warnings_for("let count = 1\nsay cuont + 1");
    assert_eq!(w.len(), 1, "{:?}", w);
    let d = &w[0];
    assert_eq!(d.code, Code::UnknownName);
    assert_eq!((d.span.start.line, d.span.start.col), (2, 5));
    assert_eq!((d.span.end.line, d.span.end.col), (2, 10));
    assert_eq!(d.help.as_deref(), Some("did you mean 'count'?"));
    assert_eq!(d.fixes.len(), 1);
    assert_eq!(d.fixes[0].replacement, "count");
    assert_eq!(d.fixes[0].span, d.span);
}

#[test]
fn unknown_names_inside_interpolation_are_located() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let w = warnings_for("let name = \"x\"\nsay \"hi {nmae}!\"");
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].code, Code::UnknownName);
    assert_eq!((w[0].span.start.line, w[0].span.start.col), (2, 10));
}

#[test]
fn builtins_modules_and_shadowing_are_known() {
    assert!(
        codes("println(len([1]))\nprintln(math.sqrt(4.0))\nlet len = 3\nprintln(len)").is_empty()
    );
    assert!(codes("println(None)\nprintln(null)\nprintln(Some(1))\nprintln(Ok(1))").is_empty());
}

#[test]
fn use_before_definition_only_in_the_same_frame() {
    assert_eq!(
        codes("println(later)\nlet later = 1"),
        vec![Code::UseBeforeDefinition]
    );
    // A function body runs when called, after the global exists.
    assert!(codes("fn f() { return later }\nlet later = 1\nprintln(f())").is_empty());
    // `let x = x + 1` reads the outer x.
    assert!(codes("let x = 1\nfn g() {\n  let x = x + 1\n  return x\n}").is_empty());
}

#[test]
fn hoisted_functions_are_not_used_before_definition() {
    // Top-level functions run before the statements above them
    // (semantics::hoist), so these calls are fine.
    assert!(codes("let a = mean([1, 2])\nfn mean(xs) { return sum(xs) / len(xs) }").is_empty());
    assert!(codes("println(is_even(4))\nfn is_even(n) { if n == 0 { return true } return is_odd(n - 1) }\nfn is_odd(n) { if n == 0 { return false } return is_even(n - 1) }").is_empty());
    assert!(codes("let k = 2\nprintln(f())\nfn f() { return k }").is_empty());
    // A function reading a later top-level variable runs after it: a call
    // above that variable is still reported, with where it becomes usable.
    let w = warnings_for("println(f())\nlet k = 2\nprintln(f())\nfn f() { return k }");
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].code, Code::UseBeforeDefinition);
    assert_eq!(w[0].span.start.line, 1);
    assert!(
        w[0].help.as_deref().is_some_and(|h| h.contains("line 3")),
        "{:?}",
        w[0].help
    );
    // A name defined twice is not hoisted.
    assert_eq!(
        codes("println(f())\nfn f() { return 1 }\nfn f() { return 2 }"),
        vec![Code::UseBeforeDefinition]
    );
}

#[test]
fn invalid_operators_follow_the_shared_rules() {
    assert_eq!(codes("println(\"a\" - 1)"), vec![Code::InvalidOperator]);
    assert_eq!(codes("println([1] - [2])"), vec![Code::InvalidOperator]);
    assert_eq!(codes("println([1] + 2)"), vec![Code::InvalidOperator]);
    assert_eq!(codes("println(1 + true)"), vec![Code::InvalidOperator]);
    // String + anything concatenates; numbers mix; strings compare.
    assert!(
        codes("println(\"a\" + 1)\nprintln(1 + 2.5)\nprintln(\"a\" < \"b\")\nprintln(7 / 2)")
            .is_empty()
    );
    // Two arrays concatenate.
    assert!(codes("println([1] + [2])\nlet mut xs = [1]\nxs += [\"a\"]").is_empty());
}

#[test]
fn struct_fields_are_typed_and_checked() {
    let src = "struct Point { x: Int, y: Int }\n";
    assert_eq!(
        codes(&format!("{}let p = Point {{ x: 1, y: \"2\" }}", src)),
        vec![Code::TypeMismatch]
    );
    assert_eq!(
        codes(&format!("{}let p = Point {{ x: 1, y: 2, z: 3 }}", src)),
        vec![Code::UnknownField]
    );
    assert_eq!(
        codes(&format!("{}let p = Point {{ x: 1 }}", src)),
        vec![Code::MissingField]
    );
    let w = warnings_for(&format!(
        "{}let p = Point {{ x: 1, y: 2 }}\nprintln(p.yy)",
        src
    ));
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].code, Code::UnknownField);
    assert_eq!(w[0].fixes[0].replacement, "y");
    assert_eq!(
        codes(&format!(
            "{}let p = Point {{ x: 1, y: 2 }}\nlet s: String = p.x",
            src
        )),
        vec![Code::TypeMismatch]
    );
}

#[test]
fn struct_methods_embedding_and_statics() {
    let src = "struct A { street: String }\n\
               struct B { name: String, has addr: A }\n\
               impl B {\n  fn new(n) { return B { name: n, addr: A { street: \"s\" } } }\n  fn label(it) { return it.name + it.street }\n}\n\
               let b = B.new(\"x\")\n\
               println(b.street)\nprintln(b.label())\nprintln(b.len())";
    assert!(codes(src).is_empty(), "{:?}", warnings_for(src));
    let bad = format!("{}\nprintln(b.lable())", src);
    let w = warnings_for(&bad);
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].code, Code::UnknownField);
    assert_eq!(w[0].help.as_deref(), Some("did you mean 'label'?"));
    assert_eq!(
        codes(&format!("{}\nprintln(b.label(1))", src)),
        vec![Code::Arity]
    );
}

#[test]
fn generic_struct_fields_are_instantiated() {
    let src = "struct Box<T> { value: T }\nlet b = Box { value: 42 }\nlet s: String = b.value";
    assert_eq!(codes(src), vec![Code::TypeMismatch]);
    assert!(
        codes("struct Box<T> { value: T }\nlet b = Box { value: 42 }\nlet n: Int = b.value")
            .is_empty()
    );
}

#[test]
fn unknown_module_member_suggests() {
    let w = warnings_for("println(math.sqr(4))");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].code, Code::UnknownMember);
    assert_eq!(w[0].fixes[0].replacement, "sqrt");
    // A user variable named like a module is not the module.
    assert!(codes("let math = { sqr: 1 }\nprintln(math.sqr)").is_empty());
}

#[test]
fn element_types_of_arrays() {
    assert_eq!(
        codes("let xs: [Int] = [1, \"a\"]"),
        vec![Code::TypeMismatch]
    );
    assert!(codes("let xs: [Float] = [1, 2.5]").is_empty());
    assert_eq!(
        codes("let xs: [[Int]] = [[\"a\"]]"),
        vec![Code::TypeMismatch]
    );
    // Unannotated arrays may be heterogeneous and grow with anything.
    assert!(codes("let mut xs = [1]\nxs = push(xs, \"a\")").is_empty());
}

#[test]
fn function_types_in_annotations() {
    assert!(codes("let f: fn(Int) -> Int = fn(x) { x * 2 }\nprintln(f(2))").is_empty());
    assert_eq!(
        codes("let f: fn(Int) -> Int = fn(x) { x * 2 }\nprintln(f(\"a\"))"),
        vec![Code::ArgumentType]
    );
    assert_eq!(
        codes("fn apply(f: fn(Int) -> Int, x: Int) -> Int { return f(x) }\nprintln(apply(fn(s: String) { s }, 1))"),
        vec![Code::ArgumentType]
    );
    assert_eq!(codes("let f: fn(Int) -> Int = 5"), vec![Code::TypeMismatch]);
    // The lambda parameter gets the annotated type, so misuse is caught.
    assert_eq!(
        codes("let f: fn(String) -> Int = fn(s) { s - 1 }"),
        vec![Code::InvalidOperator]
    );
}

#[test]
fn lambda_parameters_are_inferred_from_higher_order_builtins() {
    assert_eq!(
        codes("let xs = [\"a\", \"b\"]\nlet ys = map(xs, fn(s) { s - 1 })"),
        vec![Code::InvalidOperator]
    );
    let a = analysis("let xs = [1, 2]\nlet ys = map(xs, fn(n) { n * 2.0 })\nlet zs = filter(xs, fn(n) { n > 1 })");
    let ty_of = |name: &str| {
        a.index
            .occurrences
            .iter()
            .enumerate()
            .find(|(_, o)| o.name == name && o.is_def())
            .and_then(|(id, _)| a.facts.def_types.get(&id))
            .map(|t| t.to_string())
    };
    assert_eq!(ty_of("ys").as_deref(), Some("[Float]"));
    assert_eq!(ty_of("zs").as_deref(), Some("[Int]"));
    assert_eq!(ty_of("n").as_deref(), Some("Int"));
}

#[test]
fn local_inference_feeds_hover_types() {
    let a = analysis(
        "let n = 1\nlet s = \"x\" + str(n)\nlet o = Some(n)\nfn add(a: Int, b: Int) { return a + b }\nlet r = add(1, 2)",
    );
    let types: std::collections::HashMap<String, String> = a
        .facts
        .def_types
        .iter()
        .map(|(id, t)| (a.index.occurrences[*id].name.clone(), t.to_string()))
        .collect();
    assert_eq!(types["n"], "Int");
    assert_eq!(types["s"], "String");
    assert_eq!(types["o"], "?Int");
    assert_eq!(types["add"], "fn(Int, Int) -> Int");
    assert_eq!(types["r"], "Int");
}

#[test]
fn mutable_variables_are_widened_across_assignments() {
    // x is assigned a String later (even inside a loop): no stale Int.
    let src = "let mut x = 0\nfor i in [1] {\n  println(x - 1)\n  x = \"done\"\n}";
    assert!(codes(src).is_empty(), "{:?}", warnings_for(src));
    let a = analysis("let mut n = 0\nn = n + 1");
    let ty = a.facts.def_types.values().next().map(|t| t.to_string());
    assert_eq!(ty.as_deref(), Some("Int"));
}

#[test]
fn missing_return_and_unreachable_code() {
    assert_eq!(
        codes("fn f() -> Int { let y = 1 }"),
        vec![Code::MissingReturn]
    );
    assert_eq!(
        codes("fn f(x: Int) -> Int {\n  if x > 0 { return 1 }\n}"),
        vec![Code::MissingReturn]
    );
    assert!(codes("fn f(x: Int) -> Int {\n  if x > 0 { return 1 }\n  return 0\n}").is_empty());
    assert!(codes("fn f(x: Int) -> Int {\n  if x > 0 { 1 } else { 2 }\n}").is_empty());
    assert!(codes("fn f(x: Int) -> Int { x * 2 }").is_empty());
    assert!(codes("fn f() -> ?Int { let y = 1 }").is_empty());
    assert!(codes("fn f() -> Int { loop { return 1 } }").is_empty());
    assert_eq!(
        codes("fn f() -> Int {\n  return 1\n  println(\"x\")\n}"),
        vec![Code::Unreachable]
    );
    assert_eq!(
        codes("for i in [1] {\n  break\n  println(i)\n}"),
        vec![Code::Unreachable]
    );
    assert_eq!(codes("fn f() -> Int { \"s\" }"), vec![Code::ReturnType]);
}

#[test]
fn adt_constructors_matches_and_exhaustiveness() {
    let src = "type Shape = Circle(Float) | Rect(Float, Float)\n";
    assert!(codes(&format!(
        "{}let s = Circle(1.0)\nmatch s {{\n  Circle(r) => println(r)\n  Rect(w, h) => println(w * h)\n}}",
        src
    ))
    .is_empty());
    assert_eq!(
        codes(&format!(
            "{}let s = Circle(1.0)\nmatch s {{\n  Circle(r) => println(r)\n}}",
            src
        )),
        vec![Code::NonExhaustiveMatch]
    );
    assert_eq!(
        codes(&format!("{}let s = Rect(1.0)", src)),
        vec![Code::Arity]
    );
    assert_eq!(
        codes(&format!("{}let s = Circle(\"r\")", src)),
        vec![Code::ArgumentType]
    );
    // Pattern fields are typed from the variant.
    assert_eq!(
        codes(&format!(
            "{}let s = Circle(1.0)\nmatch s {{\n  Circle(r) => println(r - \"x\")\n  _ => println(0)\n}}",
            src
        )),
        vec![Code::InvalidOperator]
    );
    // Unit variants are values and patterns, not bindings.
    assert!(codes(
        "type Color = Red | Green\nlet c = Red\nmatch c {\n  Red => println(1)\n  Green => println(2)\n}"
    )
    .is_empty());
}

#[test]
fn match_expression_type_is_the_join_of_its_arms() {
    let a = analysis(
        "let n = 3\nlet s = match n {\n  0 => \"none\",\n  1 | 2 => \"few\",\n  x if x < 10 => \"some {x}\",\n  _ => \"many\",\n}\nlet b = match n { 0 => { let t = 1\n t + 1 }, _ => 5 }",
    );
    let ty_of = |name: &str| {
        a.index
            .occurrences
            .iter()
            .enumerate()
            .find(|(_, o)| o.name == name && o.is_def())
            .and_then(|(id, _)| a.facts.def_types.get(&id))
            .map(|t| t.to_string())
    };
    assert_eq!(ty_of("s").as_deref(), Some("String"));
    assert_eq!(ty_of("b").as_deref(), Some("Int"));
    assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
    // The joined type is checked against a declared one.
    assert_eq!(
        codes("let n = 1\nlet s: Int = match n { 0 => \"zero\", _ => \"other\" }"),
        vec![Code::TypeMismatch]
    );
    // Bindings are visible in the guard and typed from the subject.
    assert_eq!(
        codes("let n = 1\nlet s = match n { x if x - \"a\" => 1, _ => 2 }"),
        vec![Code::InvalidOperator]
    );
}

#[test]
fn match_exhaustiveness_with_guards_and_or_patterns() {
    let src = "type Shape = Circle(Float) | Rect(Float, Float) | Square(Float, Float)\nlet s = Circle(1.0)\n";
    // An or-pattern covers each alternative.
    assert!(codes(&format!(
        "{}let a = match s {{\n  Circle(r) => r,\n  Rect(w, h) | Square(w, h) => w * h,\n}}",
        src
    ))
    .is_empty());
    // A guarded arm covers nothing.
    assert_eq!(
        codes(&format!(
            "{}let a = match s {{\n  Circle(r) if r > 1.0 => r,\n  Rect(w, h) | Square(w, h) => w * h,\n}}",
            src
        )),
        vec![Code::NonExhaustiveMatch]
    );
    assert!(codes(&format!(
        "{}let a = match s {{\n  Circle(r) if r > 1.0 => r,\n  Circle(r) => 0.0,\n  Rect(w, h) | Square(w, h) => w * h,\n}}",
        src
    ))
    .is_empty());
    // A guarded catch-all is not a catch-all.
    assert_eq!(
        codes("let b = true\nmatch b {\n  true => println(1)\n  x if x => println(2)\n}"),
        vec![Code::NonExhaustiveMatch]
    );
    assert!(codes("let b = true\nmatch b {\n  true | false => println(1)\n}").is_empty());
}

#[test]
fn or_pattern_alternatives_must_bind_the_same_names() {
    let err = match analyze(
        "let v = Some(1)\nmatch v {\n  Some(x) | None => say 1\n}",
        &CheckOptions::default(),
    ) {
        Err(FrontendError::Parse { message, .. }) => message,
        _ => panic!("expected a parse error"),
    };
    assert!(
        err.contains("every alternative of an or-pattern must bind the same names"),
        "{}",
        err
    );
    // The same names in any order, and unit variants, are fine.
    assert!(codes("type P = A(Int, Int) | B(Int, Int)\nlet p = A(1, 2)\nmatch p {\n  A(x, y) | B(y, x) => println(x + y)\n}").is_empty());
}

#[test]
fn immutable_assignment_is_reported() {
    assert_eq!(codes("let x = 1\nx = 2"), vec![Code::ImmutableAssign]);
    assert_eq!(
        codes("let p = { a: 1 }\np.a = 2"),
        vec![Code::ImmutableAssign]
    );
    assert!(codes("let mut x = 1\nx = 2\nfn f(a) { a = 3 }").is_empty());
}

#[test]
fn method_receivers_are_read_only_unless_mut_it() {
    let counter = "struct C { n: Int }\nimpl C {\n    fn inc(mut it) { it.n += 1 }\n    fn get(it) { return it.n }\n}\nfn make() { return C { n: 0 } }\n";
    // Writing to a plain receiver.
    assert_eq!(
        codes("struct P { n: Int }\nimpl P {\n    fn bump(it) { it.n += 1 }\n}"),
        vec![Code::ImmutableAssign]
    );
    assert_eq!(
        codes("struct P { xs: [Int] }\nimpl P {\n    fn add(it, x: Int) { it.xs.push(x) }\n}"),
        vec![Code::ImmutableAssign]
    );
    assert_eq!(
        codes("struct P { n: Int }\nimpl P {\n    fn reset(it) { it = P { n: 0 } }\n}"),
        vec![Code::ImmutableAssign]
    );
    // A `mut it` receiver may be updated, through any place.
    assert!(codes(&format!(
        "{counter}let mut c = make()\nc.inc()\nlet mut cs = [make()]\ncs[0].inc()\nlet mut o = {{ c: make() }}\no.c.inc()"
    ))
    .is_empty());
    // ... but not on an immutable root or a temporary.
    assert_eq!(
        codes(&format!("{counter}let c = make()\nc.inc()")),
        vec![Code::ImmutableAssign]
    );
    assert_eq!(
        codes(&format!("{counter}make().inc()")),
        vec![Code::ImmutableAssign]
    );
    // Read-only methods are fine anywhere; a copy of `it` is mutable.
    assert!(codes(&format!(
        "{counter}let c = make()\nc.get()\nmake().get()\nimpl C {{\n    fn bumped(it) {{\n        let mut copy = it\n        copy.n += 1\n        return copy\n    }}\n}}"
    ))
    .is_empty());
    // A `mut it` method calling another one on `it`; a plain one cannot.
    assert!(codes(&format!(
        "{counter}impl C {{\n    fn twice(mut it) {{\n        it.inc()\n        it.inc()\n    }}\n}}"
    ))
    .is_empty());
    assert_eq!(
        codes(&format!(
            "{counter}impl C {{\n    fn bad(it) {{\n        it.inc()\n    }}\n}}"
        )),
        vec![Code::ImmutableAssign]
    );
}

#[test]
fn nested_push_on_an_immutable_root_is_reported() {
    // The method form updates the place, so its root must be mutable.
    assert_eq!(
        codes("let grid = [[1]]\ngrid[0].push(2)"),
        vec![Code::ImmutableAssign]
    );
    assert_eq!(
        codes("struct Bag { items: [Int] }\nlet b = Bag { items: [] }\nb.items.pop()"),
        vec![Code::ImmutableAssign]
    );
    assert!(codes("let mut grid = [[1]]\ngrid[0].push(2)\ngrid[0].pop()").is_empty());
    // Unknown receivers may have their own `push` method: not reported.
    assert!(codes("let o = { a: [1] }\no.a.push(2)").is_empty());
    // A plain variable keeps its rule (an immutable `xs.push(v)` is pure).
    assert!(codes("let xs = [1]\nlet ys = xs.push(2)").is_empty());
}

#[test]
fn not_callable() {
    assert_eq!(codes("let c = 5\nc()"), vec![Code::NotCallable]);
}

#[test]
fn expected_failures_are_not_reported() {
    assert!(codes("assert_throws(fn() { println(undefined_thing - 1) })").is_empty());
}

#[test]
fn interfaces_are_values() {
    let src = "interface Shape { fn area() -> Float }\nstruct Sq { s: Float }\nimpl Sq { fn area(it) -> Float { return it.s * it.s } }\nprintln(satisfies(Sq { s: 1.0 }, Shape))";
    assert!(codes(src).is_empty(), "{:?}", warnings_for(src));
}

#[test]
fn nested_generic_annotations_and_tuples_parse() {
    assert!(
        codes("let x: Option<Option<Int>> = None\nlet t: (Int, String) = (1, \"a\")").is_empty()
    );
    assert_eq!(
        codes("let t: (Int, String) = (1, 2)"),
        vec![Code::TypeMismatch]
    );
    assert_eq!(codes("let k: Strng = \"x\""), vec![Code::UnknownType]);
}

#[test]
fn strict_makes_every_diagnostic_an_error() {
    let e = errors_for("println(\"a\" - 1)\nprintln(nope)");
    assert_eq!(e.len(), 2);
    assert!(e.iter().all(|d| d.is_error()));
}

#[test]
fn native_imports_bind_their_names() {
    let src = "import native \"libs/libmath\" as m\nprintln(m.add(1, 2))\nimport { mul } from native \"libs/libmath\"\nprintln(mul(2, 3))";
    assert!(codes(src).is_empty(), "{:?}", warnings_for(src));
    assert_eq!(
        codes("import { mul } from native \"libs/libmath\"\nprintln(mull(1))"),
        vec![Code::UnknownName]
    );
}

// ---------------------------------------------------------------------
// Edition 2027: declared types are enforced (docs/editions/2027.md)
// ---------------------------------------------------------------------

fn check_in(source: &str, strict: bool, edition: Edition) -> Vec<Diagnostic> {
    analyze(
        source,
        &CheckOptions {
            strict,
            edition: Some(edition),
            ..CheckOptions::default()
        },
    )
    .expect("test source parses")
    .diagnostics
}

/// Every code's `forge explain` example: a warning in 2026 (or not reported,
/// for a code new in 2027), and in 2027 an error exactly when the code
/// contradicts a declaration or is an edition rule.
#[test]
fn edition_2027_promotes_exactly_the_declared_type_codes() {
    use crate::typechecker::diagnostics::tests::check_example;
    for code in Code::ALL {
        let in_2026 = check_example(*code, Edition::E2026);
        let in_2027 = check_example(*code, Edition::E2027);
        assert!(
            in_2026.iter().all(|d| !d.is_error()),
            "{}: 2026 must only warn: {:?}",
            code,
            in_2026
        );
        let d = in_2027
            .iter()
            .find(|d| d.code == *code)
            .unwrap_or_else(|| panic!("{} example does not report {}", code, code));
        assert_eq!(
            d.is_error(),
            code.contradicts_declaration() || code.is_edition_error(),
            "{} in 2027: {:?}",
            code,
            d
        );
    }
}

#[test]
fn edition_2027_promoted_codes() {
    let promoted: Vec<&str> = Code::ALL
        .iter()
        .filter(|c| c.contradicts_declaration())
        .map(|c| c.as_str())
        .collect();
    // docs/editions/2027.md lists these; change both together.
    assert_eq!(
        promoted,
        vec!["T0001", "T0002", "T0003", "T0012", "T0015", "T0016", "T0020", "T0021"]
    );
}

#[test]
fn edition_2027_argument_return_and_let_mismatches_are_errors() {
    for (src, code) in [
        ("let x: Int = \"hello\"", Code::TypeMismatch),
        (
            "fn f(xs: [Int]) -> Int { return xs[0] }\nprintln(f([\"a\"]))",
            Code::ArgumentType,
        ),
        ("fn f() -> Int { return \"no\" }", Code::ReturnType),
        ("fn f() -> Int { \"no\" }", Code::ReturnType),
        (
            "struct P { x: Int, y: Int }\nlet p = P { x: 1 }",
            Code::MissingField,
        ),
        ("let k: Strng = \"x\"", Code::UnknownType),
    ] {
        let old = check_in(src, false, Edition::E2026);
        let new = check_in(src, false, Edition::E2027);
        assert_eq!(old.len(), 1, "{}: {:?}", src, old);
        assert_eq!(new.len(), 1, "{}: {:?}", src, new);
        assert_eq!((old[0].code, new[0].code), (code, code), "{}", src);
        assert!(!old[0].is_error(), "2026 warns: {}", src);
        assert!(new[0].is_error(), "2027 rejects: {}", src);
    }
}

#[test]
fn edition_2027_keeps_inferred_and_engine_rule_diagnostics_as_warnings() {
    for src in [
        // Engine rules.
        "fn add(a, b) { return a + b }\nprintln(add(1))",
        "let total = \"3\" - 1",
        "println(coutn)",
        // Inferred Option type.
        "let o = Some(1)\nprintln(unwrap_or(o, \"x\"))",
        // Flow analysis.
        "fn sign(n: Int) -> Int {\n  if n > 0 { return 1 }\n}",
        // Inferred return type of a method against an interface.
        "power Named { fn name() -> String }\nthing Robot { id: Int }\ngive Robot the power Named { fn name(it) { return it.id } }",
    ] {
        let new = check_in(src, false, Edition::E2027);
        assert!(!new.is_empty(), "{} reports something", src);
        assert!(new.iter().all(|d| !d.is_error()), "{}: {:?}", src, new);
    }
}

#[test]
fn strict_in_2027_still_makes_every_diagnostic_an_error() {
    let e = check_in("println(\"a\" - 1)\nprintln(nope)", true, Edition::E2027);
    assert_eq!(e.len(), 2);
    assert!(e.iter().all(|d| d.is_error()));
}

#[test]
fn unannotated_code_is_clean_in_2027() {
    let src = "let xs = [1, 2, 3]\nfn total(v) { let mut s = 0\nfor x in v { s = s + x }\nreturn s }\nprintln(total(xs))\nlet mut y = 1\ny = \"now a string\"";
    assert!(check_in(src, false, Edition::E2027).is_empty());
}

#[test]
fn generic_parameters_are_consistent_per_call() {
    let first = "fn first<T>(xs: [T]) -> T { return xs[0] }\n";
    // `first([1, 2])` is an Int.
    let e = check_in(
        &format!("{}let n: String = first([1, 2])", first),
        false,
        Edition::E2027,
    );
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].is_error() && e[0].message.contains("assigned Int"));
    assert!(check_in(
        &format!("{}let n: Int = first([1, 2])", first),
        false,
        Edition::E2027
    )
    .is_empty());

    let pair = "fn pair<T>(a: T, b: T) -> [T] { return [a, b] }\n";
    let e = check_in(&format!("{}pair(1, \"x\")", pair), false, Edition::E2027);
    assert_eq!(e.len(), 1, "{:?}", e);
    assert_eq!(e[0].code, Code::ArgumentType);
    assert!(e[0].is_error());
    // Int and Float make T Float, in either order.
    for call in ["pair(1, 2.5)", "pair(2.5, 1)"] {
        let src = format!("{}let p: [Float] = {}", pair, call);
        assert!(
            check_in(&src, false, Edition::E2027).is_empty(),
            "{}: {:?}",
            call,
            check_in(&src, false, Edition::E2027)
        );
    }
}

#[test]
fn generic_structs_are_checked_in_2027() {
    let src = "struct Box<T> { value: T }\nlet b: Box<Int> = Box { value: \"s\" }";
    let e = check_in(src, false, Edition::E2027);
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].is_error());
    let src = "struct Box<T> { value: T }\nfn unbox<T>(b: Box<T>) -> T { return b.value }\nlet u: String = unbox(Box { value: 3 })";
    let e = check_in(src, false, Edition::E2027);
    assert_eq!(e.len(), 1, "{:?}", e);
    assert!(e[0].is_error() && e[0].message.contains("assigned Int"));
}

#[test]
fn prepare_instruments_annotated_code_from_2027() {
    let src = "fn f(x: Int) -> Int { return x }\nfn g(y) { return y }";
    let calls = |edition| {
        let (program, _) = prepare(
            src,
            &CheckOptions {
                edition: Some(edition),
                ..CheckOptions::default()
            },
        )
        .expect("prepares");
        format!("{:?}", program).matches("__types").count()
    };
    assert_eq!(calls(Edition::E2026), 0);
    // Argument and return of `f`; nothing in unannotated `g`.
    assert_eq!(calls(Edition::E2027), 2);
}

#[test]
fn instrumentation_leaves_out_checks_of_values_that_always_fit() {
    let checks = |src: &str| {
        let (program, _) = prepare(
            src,
            &CheckOptions {
                edition: Some(Edition::E2027),
                ..CheckOptions::default()
            },
        )
        .expect("prepares");
        format!("{:?}", program).matches("__types").count()
    };
    // Literals and Bool-valued operators fit their declared result.
    assert_eq!(
        checks("fn f(x: Int) -> Bool {\n  if x > 1 { return true }\n  return x == 0 || x < -5\n}"),
        1
    );
    assert_eq!(checks("fn f() -> String { return \"a{1}\" }"), 0);
    assert_eq!(checks("fn f() -> ?Int { return null }"), 0);
    assert_eq!(checks("fn f() -> Int { 7 }"), 0);
    // A literal that would be widened keeps its check.
    assert_eq!(checks("fn f() -> Float { return 1 }"), 1);
    assert_eq!(checks("fn f() -> Float { return 1.5 }"), 0);
    // Anything else is checked.
    assert_eq!(checks("fn f(x) -> Int { return x + 1 }"), 1);
}

#[test]
fn prepare_refuses_declared_type_errors_from_2027() {
    let src = "fn f(x: Int) { return x }\nf(\"a\")";
    let options = |edition| CheckOptions {
        edition: Some(edition),
        ..CheckOptions::default()
    };
    let (_, warnings) = prepare(src, &options(Edition::E2026)).expect("2026 runs");
    assert_eq!(warnings.len(), 1);
    match prepare(src, &options(Edition::E2027)) {
        Err(PrepareError::Type(d)) => assert!(d[0].is_error() && d[0].code == Code::ArgumentType),
        other => panic!("expected a type error, got {:?}", other.map(|(_, d)| d)),
    }
}

// Edition 2027: `push` is pure, so a discarded `push(xs, v)` does nothing
// (T0019, docs/editions/2027.md).

fn discarded_push(source: &str, edition: Edition) -> Vec<Diagnostic> {
    check_in(source, false, edition)
        .into_iter()
        .filter(|d| d.code == Code::DiscardedResult)
        .collect()
}

#[test]
fn edition_2027_discarded_push_is_an_error() {
    for src in [
        "let mut xs = [1]\npush(xs, 2)\nprintln(xs)",
        "let mut xs = []\nfor i in range(3) { push(xs, i) }",
        "let mut xs = []\nwhile len(xs) < 3 { push(xs, 1) }",
        "fn f(xs) {\n    push(xs, 1)\n    return xs\n}",
        "let mut xs = []\nfor i in range(3) { if i > 1 { push(xs, i) } else { push(xs, 0) } }",
        "let mut o = { a: [] }\npush(o.a, 1)\nprintln(o)",
        "let xs = [1]\npush(xs, 2)\nprintln(xs)",
        "let mut xs = []\ntry { push(xs, 1) } catch e { }\nprintln(xs)",
    ] {
        let ds = discarded_push(src, Edition::E2027);
        assert_eq!(ds.len(), src.matches("push(").count(), "{src}: {ds:?}");
        assert!(ds.iter().all(|d| d.is_error()), "{src}: {ds:?}");
        assert!(ds[0].message.contains("push"), "{:?}", ds[0]);
    }
    let ds = discarded_push(
        "let mut cols = []\npush(cols, 1)\nprintln(cols)",
        Edition::E2027,
    );
    assert_eq!(ds[0].line(), 2);
    let help = ds[0].help.clone().unwrap_or_default();
    assert!(help.contains("cols = push(cols, value)"), "{help}");
    assert!(help.contains("cols.push(value)"), "{help}");
}

#[test]
fn edition_2027_used_push_results_are_not_reported() {
    for src in [
        "let mut xs = []\nxs = push(xs, 1)\nprintln(xs)",
        "let xs = [1]\nlet ys = push(xs, 2)\nprintln(ys)",
        "fn f(xs) { return push(xs, 1) }",
        // The last statement of a function or lambda is its result.
        "fn f(xs) { push(xs, 1) }",
        "let acc = [1]\nlet rows = map([2], fn(x) { push(acc, x) })\nprintln(rows)",
        // The method form appends in place.
        "let mut xs = []\nxs.push(1)\nprintln(xs)",
        // A user function named push.
        "fn push(a, b) { return a }\nlet xs = []\npush(xs, 1)\nprintln(xs)",
        // The last top-level statement (the REPL prints it).
        "let xs = [1]\npush(xs, 2)",
    ] {
        let ds = discarded_push(src, Edition::E2027);
        assert!(ds.is_empty(), "{src}: {ds:?}");
    }
}

#[test]
fn edition_2026_statement_push_is_not_reported() {
    for strict in [false, true] {
        let ds = check_in(
            "let mut xs = [1]\npush(xs, 2)\nprintln(xs)",
            strict,
            Edition::E2026,
        );
        assert!(ds.iter().all(|d| d.code != Code::DiscardedResult), "{ds:?}");
    }
}

// V2 finding 7: an import that cannot be found is reported (T0020), and the
// names it would bring in are unknown, never the builtins of that name.
#[test]
fn unresolved_imports_are_reported_without_cascading() {
    for source in [
        "import { title } from \"no_such_module_here.fg\"\nprintln(title())\nlet f = title\nprintln(f())\n",
        "import \"no_such_module_here.fg\"\nprintln(title())\nprintln(len())\n",
    ] {
        for edition in [Edition::E2026, Edition::E2027] {
            let ds = check_in(source, false, edition);
            assert_eq!(ds.len(), 1, "{edition:?} {source}: {ds:?}");
            let d = &ds[0];
            assert_eq!(d.code, Code::UnresolvedImport);
            assert_eq!(d.span.start.line, 1);
            assert!(
                d.message.starts_with(
                    "cannot import 'no_such_module_here.fg': file not found (looked for no_such_module_here.fg)"
                ),
                "{}",
                d.message
            );
            assert_eq!(d.is_error(), edition == Edition::E2027);
        }
    }
    // Builtin modules are not files.
    let ds = check_in(
        "import { sqrt } from \"math\"\nprintln(sqrt(4))\n",
        false,
        Edition::E2027,
    );
    assert!(ds.is_empty(), "{ds:?}");
}

// An imported module's own names (a module-level `let mut count`, a helper
// called `title`) shadow the builtins of that spelling inside its function
// bodies, as at run time; the inferred return types must not be builtins.
#[test]
fn imported_module_names_shadow_builtins_in_its_bodies() {
    let dir = std::env::temp_dir().join(format!(
        "forge_tc_module_names_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join("counter.fg"),
        "let mut count = 0\n\
         fn bump() {\n    count = count + 1\n    return count\n}\n\
         fn get_count() { return count }\n\
         fn title() { return \"T\" }\n\
         fn heading() { return title() + \"!\" }\n\
         fn twice(n) { return bump() + n }\n",
    )
    .expect("write module");
    let main = dir.join("main.fg");
    for source in [
        "import { bump, get_count, heading } from \"counter.fg\"\nlet n = bump() + 1\nprintln(get_count() * 2 + n)\nprintln(heading() + \"?\")\n",
        "import { bump as inc, twice } from \"counter.fg\"\nprintln(inc() + twice(1) + 1)\n",
        "import \"counter.fg\"\nprintln(get_count() * 2 + bump())\n",
    ] {
        for edition in [Edition::E2026, Edition::E2027] {
            let ds = analyze(
                source,
                &CheckOptions {
                    file: Some(main.clone()),
                    edition: Some(edition),
                    ..CheckOptions::default()
                },
            )
            .expect("parses")
            .diagnostics;
            assert!(ds.is_empty(), "{edition:?} {source}: {ds:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// `import { P as Q }` of a struct, type, variant or interface is reported
// statically (T0021, at the alias) with the engines' E0019 text; renaming a
// function or variable is fine.
#[test]
fn renaming_a_type_in_an_import_is_reported() {
    let dir = std::env::temp_dir().join(format!(
        "forge_tc_import_rename_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join("shapes.fg"),
        "struct P { x: Int }\ntype Shape = Circle(Float) | Square(Float)\ninterface Named { fn name() -> String }\nfn helper() { return 1 }\nlet limit = 3\n",
    )
    .expect("write module");
    let main = dir.join("main.fg");
    let check = |source: &str, edition| {
        analyze(
            source,
            &CheckOptions {
                file: Some(main.clone()),
                edition: Some(edition),
                ..CheckOptions::default()
            },
        )
        .expect("parses")
        .diagnostics
    };
    let source = "import { helper as h, limit as max_n, P as Point, Shape as S, Circle as C, Named as N } from \"shapes.fg\"\nprintln(h() + max_n)\n";
    for edition in [Edition::E2026, Edition::E2027] {
        let ds = check(source, edition);
        let found: Vec<(&str, usize, usize, bool)> = ds
            .iter()
            .map(|d| {
                (
                    d.code.as_str(),
                    d.span.start.line,
                    d.span.start.col,
                    d.is_error(),
                )
            })
            .collect();
        let error = edition == Edition::E2027;
        assert_eq!(
            found,
            vec![
                ("T0021", 1, 44, error),
                ("T0021", 1, 60, error),
                ("T0021", 1, 73, error),
                ("T0021", 1, 85, error),
            ],
            "{edition:?}: {ds:?}"
        );
        assert_eq!(
            ds[0].message,
            "cannot import 'P' as 'Point' from 'shapes.fg': 'P' is a struct, and only functions and variables can be renamed"
        );
        assert_eq!(
            ds[0].help.as_deref(),
            Some("import it under its own name: import { P } from \"shapes.fg\"")
        );
        assert!(
            ds[2].message.contains("'Circle' is a variant"),
            "{}",
            ds[2].message
        );
        assert!(
            ds[3].message.contains("'Named' is an interface"),
            "{}",
            ds[3].message
        );
    }
    assert!(check(
        "import { helper as h, P } from \"shapes.fg\"\nprintln(h())\n",
        Edition::E2027
    )
    .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

// `import "path" as m`: `m.f(x)` is checked against the module's signature
// (arity and argument types, as for a direct import), an unknown member is
// T0008 with a suggestion, and `m.S { ... }` / `m.V(...)` patterns resolve
// to the module's struct and variants.
#[test]
fn namespace_imports_are_checked_against_the_module() {
    let dir = std::env::temp_dir().join(format!(
        "forge_tc_namespace_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join("geo.fg"),
        "let mut count = 0\n\
         fn add(a: Int, b: Int) -> Int { return a + b }\n\
         fn bump() {\n    count = count + 1\n    return count\n}\n\
         struct Point { x: Int, y: Int = 0 }\n\
         type Shape = Circle(Float) | Dot\n",
    )
    .expect("write module");
    let main = dir.join("main.fg");
    let check = |source: &str, edition| {
        analyze(
            source,
            &CheckOptions {
                file: Some(main.clone()),
                edition: Some(edition),
                ..CheckOptions::default()
            },
        )
        .expect("parses")
        .diagnostics
    };
    // Correct uses are silent in both editions.
    let ok = "import \"geo.fg\" as geo\n\
              let n: Int = geo.add(1, 2) + geo.bump()\n\
              let p = geo.Point { x: n }\n\
              let k = match geo.Circle(1.0) {\n    geo.Circle(r) => r,\n    geo.Dot => 0.0,\n}\n\
              println(p.x, k, geo.count, geo.__module__)\n";
    for edition in [Edition::E2026, Edition::E2027] {
        let ds = check(ok, edition);
        assert!(ds.is_empty(), "{edition:?}: {ds:?}");
    }
    let found = |source: &str| -> Vec<(String, String)> {
        check(source, Edition::E2027)
            .iter()
            .map(|d| (d.code.as_str().to_string(), d.message.clone()))
            .collect()
    };
    // Arity and argument types, as for `import { add }`.
    let ds = found("import \"geo.fg\" as geo\nprintln(geo.add(1))\n");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].0, "T0004", "{ds:?}");
    let ds = found("import \"geo.fg\" as geo\nprintln(geo.add(1, \"x\"))\n");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].0, "T0002", "{ds:?}");
    // An unknown member, with the module's closest name.
    let ds = check(
        "import \"geo.fg\" as geo\nprintln(geo.ad(1, 2))\n",
        Edition::E2027,
    );
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].code.as_str(), "T0008");
    assert_eq!(ds[0].message, "module 'geo.fg' has no member 'ad'");
    assert_eq!(ds[0].help.as_deref(), Some("did you mean 'add'?"));
    assert_eq!((ds[0].span.start.line, ds[0].span.start.col), (2, 13));
    let ds = found("import \"geo.fg\" as geo\nlet p = geo.Pointt { x: 1 }\n");
    assert_eq!(
        ds,
        vec![(
            "T0008".to_string(),
            "module 'geo.fg' has no struct 'Pointt'".to_string()
        )]
    );
    // A namespaced pattern naming no member of the namespace (the engines'
    // E0013), at the member's position; field patterns are still typed.
    let ds = check(
        "import \"geo.fg\" as geo\nmatch geo.Dot {\n    geo.Circel(r) => println(r),\n    _ => println(0),\n}\n",
        Edition::E2027,
    );
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].code.as_str(), "T0008");
    assert_eq!(ds[0].message, "module 'geo.fg' has no member 'Circel'");
    assert_eq!(ds[0].help.as_deref(), Some("did you mean 'Circle'?"));
    assert_eq!((ds[0].span.start.line, ds[0].span.start.col), (3, 9));
    assert!(found(
        "import \"geo.fg\" as geo\nmatch geo.Circle(1.0) {\n    geo.Circle(r) => println(r + 1.0),\n    geo.Dot => println(0),\n}\n"
    )
    .is_empty());
    // The namespace binding is immutable.
    let ds = found("import \"geo.fg\" as geo\ngeo.count = 3\n");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(ds[0].0, "T0017", "{ds:?}");
    // A local of the same name shadows the namespace.
    assert!(check(
        "import \"geo.fg\" as geo\nfn f(geo) { return geo.anything }\nprintln(f({anything: 1}))\n",
        Edition::E2027
    )
    .is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

// V2 finding 22: `Object<T>` is a typed dictionary that object literals
// and JSON objects satisfy; `Map<K, V>` stays the Map value type, and
// annotating an object as one says how to fix it.
#[test]
fn typed_objects_check_their_values() {
    let fine = "let ages: Object<Int> = { ada: 36, alan: 41 }\n\
                let n: Int = ages.ada + ages[\"alan\"]\n\
                let mut prices: Object<Float> = { a: 1, b: 2.5 }\n\
                prices.c = 3\n\
                prices[\"d\"] = 4.5\n\
                let parsed: Object<[String]> = json.parse(\"{}\")\n\
                let any: Object = ages\n\
                let empty: Object<String> = {}\n\
                let maybe: ?Object<Int> = { x: 1 }\n\
                fn total(c: Object<Int>) -> Int {\n    let mut s = 0\n    for k, v in c {\n        s = s + v\n    }\n    return s\n}\n\
                println(n, total(ages), total({ z: 1 }), parsed, any, empty, maybe, prices)\n";
    assert!(errors_for(fine).is_empty(), "{:?}", errors_for(fine));

    let found = |src: &str| -> Vec<(Code, String)> {
        errors_for(src)
            .into_iter()
            .map(|d| (d.code, d.message))
            .collect()
    };
    assert_eq!(
        found("let c: Object<Int> = { a: 1, b: \"x\" }"),
        vec![(
            Code::TypeMismatch,
            "type mismatch: 'c' declared as Object<Int> but assigned Object<String>".to_string()
        )]
    );
    assert_eq!(
        found("fn f(c: Object<Int>) { return c }\nprintln(f({ a: true }))"),
        vec![(
            Code::ArgumentType,
            "argument 1 of 'f': expected Object<Int> but got Object<Bool>".to_string()
        )]
    );
    assert_eq!(
        found("let c: Object<Int> = { a: 1 }\nlet s: String = c.a"),
        vec![(
            Code::TypeMismatch,
            "type mismatch: 's' declared as String but assigned Int".to_string()
        )]
    );
    assert_eq!(
        found("let mut c: Object<Int> = { a: 1 }\nc.b = \"x\""),
        vec![(
            Code::TypeMismatch,
            "type mismatch: field 'b' is Int but assigned String".to_string()
        )]
    );
    assert_eq!(
        found("let mut c: Object<Int> = {}\nc[\"k\"] = [1]").len(),
        1
    );
    // A Map annotation on an object: the hint names `Object<T>`.
    let ds = errors_for("let c: Map<String, Int> = { a: 1 }");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(
        ds[0].message,
        "type mismatch: 'c' declared as Map<String, Int> but assigned Object"
    );
    assert_eq!(
        ds[0].help.as_deref(),
        Some("an object is not a Map: annotate it Object<Int> (an object whose values are Int), or build a Map with map()")
    );
    // An `Object<T>` is not a Map either.
    assert_eq!(
        found("let c: Object<Int> = { a: 1 }\nlet m: Map<String, Int> = c").len(),
        1
    );
}

#[test]
fn imports_are_not_resolved_when_skipped() {
    let ds = analyze(
        "import { title } from \"no_such_module_here.fg\"\nprintln(title())\n",
        &CheckOptions {
            skip_imports: true,
            edition: Some(Edition::E2027),
            ..CheckOptions::default()
        },
    )
    .expect("parses")
    .diagnostics;
    assert!(
        ds.iter().all(|d| d.code != Code::UnresolvedImport),
        "{ds:?}"
    );
}

#[test]
fn structs_fit_interfaces_inside_generic_types() {
    let src = "interface Shape { fn area() -> Float }\nstruct Circle { r: Float }\nimpl Shape for Circle { fn area(it) -> Float { return it.r } }\nfn wrapped() -> Result<Shape, String> { return Ok(Circle { r: 2.0 }) }\nfn arr() -> [Shape] { return [Circle { r: 3.0 }] }\nfn opt() -> ?Shape { return Some(Circle { r: 1.0 }) }";
    let w = warnings_for(src);
    assert!(w.is_empty(), "{:?}", w);
    // A struct that does not satisfy the interface is still reported.
    let bad = "interface Shape { fn area() -> Float }\nstruct Point { x: Int }\nfn arr() -> [Shape] { return [Point { x: 1 }] }";
    let w = warnings_for(bad);
    assert!(
        w.iter().any(|w| w.message.contains("does not satisfy")),
        "{:?}",
        w
    );
}

// V3 findings 8 and 9: a `type` name can be imported and used in
// annotations, and a name a module imports (a re-export) is checked
// against its definition in the module that defines it.
#[test]
fn imported_types_and_reexports_are_checked() {
    let dir = std::env::temp_dir().join(format!(
        "forge_tc_reexports_{}_{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(dir.join("pkg")).expect("temp dir");
    std::fs::write(
        dir.join("pkg/core.fg"),
        "fn twice(x: Int) -> Int { return x * 2 }\nstruct Pt { x: Int }\ntype Tok = Num(Int) | End\n",
    )
    .expect("write module");
    std::fs::write(
        dir.join("pkg/lib.fg"),
        "import { twice as double, Pt, Tok, Num, End } from \"core.fg\"\nfn quad(x: Int) -> Int { return double(double(x)) }\n",
    )
    .expect("write module");
    let main = dir.join("main.fg");
    let check = |source: &str, edition| {
        analyze(
            source,
            &CheckOptions {
                file: Some(main.clone()),
                edition: Some(edition),
                ..CheckOptions::default()
            },
        )
        .expect("parses")
        .diagnostics
    };
    let clean = "import { Tok, Num, End } from \"pkg/core.fg\"\n\
                 import { double, quad, Pt } from \"pkg/lib.fg\"\n\
                 import \"pkg/lib.fg\" as lib\n\
                 fn show(t: Tok) -> String {\n    return match t {\n        Num(n) => str(n),\n        End => \"end\",\n    }\n}\n\
                 let p: Pt = lib.Pt { x: 1 }\n\
                 println(show(Num(double(2))) + str(quad(1)) + str(p.x))\n";
    for edition in [Edition::E2026, Edition::E2027] {
        let ds = check(clean, edition);
        assert!(ds.is_empty(), "{edition:?}: {ds:?}");
    }
    // The re-exported function keeps its signature (under the alias).
    let ds = check(
        "import { double } from \"pkg/lib.fg\"\nprintln(double(\"x\"))\n",
        Edition::E2027,
    );
    assert_eq!(
        ds.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        vec!["T0002"],
        "{ds:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
