use super::*;
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::Parser;
#[cfg(feature = "jit")]
use crate::vm::jit::tier::JitMode;

fn parse_program(source: &str) -> crate::parser::ast::Program {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().expect("lexer error");
    let mut parser = Parser::new(tokens);
    parser.parse_program().expect("parse error")
}

fn run_on_interpreter_value(source: &str) -> String {
    let program = parse_program(source);
    let mut interpreter = Interpreter::new();
    let value = interpreter.run_repl(&program).expect("interpreter error");
    value.to_string()
}

fn run_on_vm(source: &str) -> Vec<String> {
    let program = parse_program(source);
    let chunk = compiler::compile(&program).expect("compile error");
    let mut vm = VM::new();
    vm.execute(&chunk).expect("vm error");
    vm.output.clone()
}

fn run_on_vm_value(source: &str) -> String {
    let program = parse_program(source);
    let chunk = compiler::compile_repl(&program).expect("compile error");
    let mut vm = VM::new();
    let value = vm.execute(&chunk).expect("vm error");
    value.display(&vm.gc)
}

fn run_on_bytecode_value(source: &str) -> String {
    let program = parse_program(source);
    let chunk = compiler::compile_repl(&program).expect("compile error");
    let bytes = serialize::serialize_chunk(&chunk).expect("serialize error");
    let restored = serialize::deserialize_chunk(&bytes).expect("deserialize error");
    let mut vm = VM::new();
    let value = vm.execute(&restored).expect("vm error");
    value.display(&vm.gc)
}

#[cfg(feature = "jit")]
fn run_on_jit_value(source: &str) -> String {
    let program = parse_program(source);
    let chunk = compiler::compile_repl(&program).expect("compile error");

    let mut vm = VM::new();
    vm.set_jit_mode(JitMode::Eager);
    let value = vm.execute(&chunk).expect("jit-assisted vm error");
    value.display(&vm.gc)
}

fn assert_cross_backend_value(source: &str, expected: &str) {
    let interp = run_on_interpreter_value(source);
    let vm = run_on_vm_value(source);
    let bytecode = run_on_bytecode_value(source);

    assert_eq!(interp, expected);
    assert_eq!(vm, expected);
    assert_eq!(bytecode, expected);

    #[cfg(feature = "jit")]
    {
        let jit = run_on_jit_value(source);
        assert_eq!(jit, expected);
    }
}

fn assert_cross_backend_error_contains(source: &str, expected: &str) {
    let program = parse_program(source);

    let mut interpreter = Interpreter::new();
    let interp_err = interpreter
        .run_repl(&program)
        .expect_err("interpreter should error")
        .to_string();

    let chunk = compiler::compile_repl(&program).expect("compile error");

    let mut vm = VM::new();
    let vm_err = vm.execute(&chunk).expect_err("vm should error").to_string();

    let bytes = serialize::serialize_chunk(&chunk).expect("serialize error");
    let restored = serialize::deserialize_chunk(&bytes).expect("deserialize error");
    let mut bytecode_vm = VM::new();
    let bytecode_err = bytecode_vm
        .execute(&restored)
        .expect_err("bytecode should error")
        .to_string();

    #[cfg(feature = "jit")]
    let jit_err = {
        let mut jit_vm = VM::new();
        jit_vm.set_jit_mode(JitMode::Eager);
        jit_vm
            .execute(&chunk)
            .expect_err("jit-assisted vm should error")
            .to_string()
    };

    assert!(
        interp_err.contains(expected),
        "interpreter error: {}",
        interp_err
    );
    assert!(vm_err.contains(expected), "vm error: {}", vm_err);
    assert!(
        bytecode_err.contains(expected),
        "bytecode error: {}",
        bytecode_err
    );
    #[cfg(feature = "jit")]
    assert!(jit_err.contains(expected), "jit error: {}", jit_err);
}

#[test]
fn parity_arithmetic() {
    let out = run_on_vm("println(2 + 3)\nprintln(10 - 4)\nprintln(6 * 7)\nprintln(15 / 3)");
    assert_eq!(out, vec!["5", "6", "42", "5"]);
}

#[test]
fn parity_variables() {
    let out = run_on_vm("let x = 42\nprintln(x)\nlet y = x + 8\nprintln(y)");
    assert_eq!(out, vec!["42", "50"]);
}

#[test]
fn parity_mutable_variables() {
    let out = run_on_vm("let mut x = 0\nx = 10\nprintln(x)\nx = x + 5\nprintln(x)");
    assert_eq!(out, vec!["10", "15"]);
}

#[test]
fn parity_string_interpolation() {
    let out = run_on_vm("let name = \"Forge\"\nprintln(\"Hello, {name}!\")");
    assert_eq!(out, vec!["Hello, Forge!"]);
}

#[test]
fn parity_if_else() {
    let out = run_on_vm("let x = 10\nif x > 5 { println(\"big\") } else { println(\"small\") }");
    assert_eq!(out, vec!["big"]);
}

#[test]
fn parity_if_else_false_branch() {
    let out = run_on_vm("let x = 3\nif x > 5 { println(\"big\") } else { println(\"small\") }");
    assert_eq!(out, vec!["small"]);
}

#[test]
fn parity_while_loop() {
    let out = run_on_vm(
        "let mut i = 0\nlet mut sum = 0\nwhile i < 5 { sum = sum + i\ni = i + 1 }\nprintln(sum)",
    );
    assert_eq!(out, vec!["10"]);
}

#[test]
fn parity_for_loop() {
    let out = run_on_vm("let items = [10, 20, 30]\nfor item in items { println(item) }");
    assert_eq!(out, vec!["10", "20", "30"]);
}

#[test]
fn parity_function_call() {
    let out = run_on_vm("fn add(a, b) { return a + b }\nlet r = add(3, 4)\nprintln(r)");
    assert_eq!(out, vec!["7"]);
}

#[test]
fn parity_recursion() {
    let out = run_on_vm(
        "fn fib(n) { if n <= 1 { return n } return fib(n - 1) + fib(n - 2) }\nprintln(fib(10))",
    );
    assert_eq!(out, vec!["55"]);
}

#[test]
fn parity_closure_capture() {
    let out = run_on_vm(
        "fn make_adder(n) { return fn(x) { return x + n } }\nlet add5 = make_adder(5)\nprintln(add5(3))",
    );
    assert_eq!(out, vec!["8"]);
}

#[test]
fn parity_closure_multiple_captures() {
    let out = run_on_vm(
        "fn make_adder(n) { return fn(x) { return x + n } }\nlet a5 = make_adder(5)\nlet a10 = make_adder(10)\nprintln(a5(1))\nprintln(a10(1))",
    );
    assert_eq!(out, vec!["6", "11"]);
}

#[test]
fn parity_higher_order() {
    let out = run_on_vm(
        "fn apply(f, v) { return f(v) }\nfn double(x) { return x * 2 }\nprintln(apply(double, 21))",
    );
    assert_eq!(out, vec!["42"]);
}

#[test]
fn parity_nested_if() {
    let out = run_on_vm(
        "let x = 15\nif x > 10 { if x > 20 { println(\"huge\") } else { println(\"big\") } } else { println(\"small\") }",
    );
    assert_eq!(out, vec!["big"]);
}

#[test]
fn parity_boolean_ops() {
    let out = run_on_vm("println(true && false)\nprintln(true || false)\nprintln(!true)");
    assert_eq!(out, vec!["false", "true", "false"]);
}

#[test]
fn parity_comparison() {
    let out = run_on_vm(
        "println(5 == 5)\nprintln(5 != 3)\nprintln(3 < 5)\nprintln(5 > 3)\nprintln(3 <= 3)\nprintln(5 >= 6)",
    );
    assert_eq!(out, vec!["true", "true", "true", "true", "true", "false"]);
}

#[test]
fn parity_array_creation() {
    let out = run_on_vm("let a = [1, 2, 3]\nprintln(a)");
    assert_eq!(out, vec!["[1, 2, 3]"]);
}

#[test]
fn parity_object_creation() {
    let out = run_on_vm("let o = { name: \"Odin\", level: 99 }\nprintln(o.name)\nprintln(o.level)");
    assert_eq!(out, vec!["Odin", "99"]);
}

#[test]
fn parity_string_concat() {
    let out = run_on_vm("let a = \"hello\"\nlet b = \" world\"\nprintln(a + b)");
    assert_eq!(out, vec!["hello world"]);
}

#[test]
fn parity_factorial() {
    let out = run_on_vm(
        "fn fact(n) { if n <= 1 { return 1 } return n * fact(n - 1) }\nprintln(fact(10))",
    );
    assert_eq!(out, vec!["3628800"]);
}

#[test]
fn parity_break_in_loop() {
    let out = run_on_vm("let mut i = 0\nwhile true { if i >= 3 { break } println(i)\ni = i + 1 }");
    assert_eq!(out, vec!["0", "1", "2"]);
}

#[test]
fn parity_continue_in_loop() {
    let out =
        run_on_vm("let mut i = 0\nwhile i < 5 { i = i + 1\nif i == 3 { continue } println(i) }");
    assert_eq!(out, vec!["1", "2", "4", "5"]);
}

#[test]
fn parity_negation() {
    let out = run_on_vm("println(-5)\nprintln(-(3 + 4))");
    assert_eq!(out, vec!["-5", "-7"]);
}

#[test]
fn parity_modulo() {
    let out = run_on_vm("println(10 % 3)\nprintln(7 % 2)");
    assert_eq!(out, vec!["1", "1"]);
}

#[test]
fn parity_null_value() {
    let out = run_on_vm("println(null)");
    assert_eq!(out, vec!["null"]);
}

#[test]
fn parity_float_arithmetic() {
    let out = run_on_vm("println(3.14 + 2.86)");
    assert_eq!(out, vec!["6"]);
}

#[test]
fn parity_nested_function_calls() {
    let out = run_on_vm(
        "fn add(a, b) { return a + b }\nfn mul(a, b) { return a * b }\nprintln(add(mul(2, 3), mul(4, 5)))",
    );
    assert_eq!(out, vec!["26"]);
}

#[test]
fn parity_empty_function() {
    let out = run_on_vm("fn noop() { }\nnoop()\nprintln(\"after\")");
    assert_eq!(out, vec!["after"]);
}

#[test]
fn parity_array_index() {
    let out = run_on_vm("let a = [10, 20, 30]\nprintln(a[0])\nprintln(a[2])");
    assert_eq!(out, vec!["10", "30"]);
}

#[test]
fn parity_match_literal() {
    let out = run_on_vm(
        "let x = 2\nmatch x { 1 => { println(\"one\") } 2 => { println(\"two\") } _ => { println(\"other\") } }",
    );
    assert_eq!(out, vec!["two"]);
}

#[test]
fn parity_match_wildcard() {
    let out =
        run_on_vm("let x = 99\nmatch x { 1 => { println(\"one\") } _ => { println(\"other\") } }");
    assert_eq!(out, vec!["other"]);
}

#[test]
fn parity_bytecode_roundtrip() {
    let source = "fn sq(n) { return n * n }\nprintln(sq(7))";
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().unwrap();
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program().unwrap();
    let chunk = compiler::compile(&program).unwrap();

    let bytes = serialize::serialize_chunk(&chunk).unwrap();
    let restored = serialize::deserialize_chunk(&bytes).unwrap();

    let mut vm = VM::new();
    vm.execute(&restored).unwrap();
    assert_eq!(vm.output, vec!["49"]);
}

#[test]
fn parity_closure_roundtrip() {
    let source = "fn make_mul(n) { return fn(x) { return x * n } }\nlet triple = make_mul(3)\nprintln(triple(7))";
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().unwrap();
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program().unwrap();
    let chunk = compiler::compile(&program).unwrap();

    let bytes = serialize::serialize_chunk(&chunk).unwrap();
    let restored = serialize::deserialize_chunk(&bytes).unwrap();

    let mut vm = VM::new();
    vm.execute(&restored).unwrap();
    assert_eq!(vm.output, vec!["21"]);
}

#[test]
fn cross_backend_parity_integer_function() {
    assert_cross_backend_value("fn square(n) { return n * n }\nsquare(9)", "81");
}

#[test]
fn cross_backend_parity_object_destructure() {
    assert_cross_backend_value(
        r#"
        let point = { x: 20, y: 22 }
        let { x, y } = point
        fn add(a, b) { return a + b }
        add(x, y)
        "#,
        "42",
    );
}

#[test]
fn cross_backend_parity_array_destructure_without_rest() {
    assert_cross_backend_value(
        r#"
        let values = [10, 32]
        let [left, right] = values
        left + right
        "#,
        "42",
    );
}

#[test]
fn cross_backend_parity_array_destructure_with_rest() {
    assert_cross_backend_value(
        r#"
        let values = [1, 2, 3]
        let [first, ...rest] = values
        [first, rest[0], rest[1]]
        "#,
        "[1, 2, 3]",
    );
}

#[test]
fn cross_backend_parity_try_catch_nested_call() {
    assert_cross_backend_value(
        r#"
        fn boom() {
            return 1 / 0
        }
        let mut status = "ok"
        try {
            boom()
        } catch err {
            status = err.type
        }
        status
        "#,
        "ArithmeticError",
    );
}

#[test]
fn cross_backend_parity_try_catch_after_loop_continue() {
    assert_cross_backend_value(
        r#"
        let mut outcome = ""
        let mut seen = 0
        while seen < 3 {
            seen += 1
            try {
                continue
            } catch err {
                outcome = "bad"
            }
        }
        try {
            let crash = 1 / 0
        } catch err {
            outcome = err.type
        }
        outcome
        "#,
        "ArithmeticError",
    );
}

#[test]
fn cross_backend_parity_safe_block_swallows_error() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    assert_cross_backend_value(
        r#"
        let mut status = "ok"
        safe {
            let crash = 1 / 0
            status = "bad"
        }
        status
        "#,
        "ok",
    );
}

#[test]
fn cross_backend_parity_retry_block_recovers() {
    assert_cross_backend_value(
        r#"
        let mut attempts = 0
        retry 3 times {
            attempts += 1
            if attempts < 3 {
                let crash = 1 / 0
            }
        }
        attempts
        "#,
        "3",
    );
}

#[test]
fn cross_backend_parity_retry_block_failure_message() {
    assert_cross_backend_error_contains(
        r#"
        retry 2 times {
            let crash = 1 / 0
        }
        "#,
        "retry failed after 2 attempts",
    );
}

#[test]
fn cross_backend_parity_timeout_block_fast_path() {
    assert_cross_backend_value(
        r#"
        let mut status = "pending"
        timeout 1 seconds {
            status = "done"
        }
        status
        "#,
        "done",
    );
}

#[test]
fn cross_backend_parity_timeout_block_expires() {
    assert_cross_backend_error_contains(
        r#"
        timeout 1 seconds {
            wait(2)
        }
        "#,
        "timeout: operation exceeded 1 second limit",
    );
}

#[test]
fn cross_backend_parity_where_filter_syntax() {
    assert_cross_backend_value(
        r#"
        let users = [{ age: 17 }, { age: 30 }, { age: 42 }]
        len(users where age >= 18)
        "#,
        "2",
    );
}

#[test]
fn cross_backend_parity_pipe_chain_syntax() {
    assert_cross_backend_value(
        r#"
        let users = [
            { name: "Zed", active: false },
            { name: "Bob", active: true },
            { name: "Alice", active: true }
        ]
        let result = users >> keep where active >> sort by name >> take 1
        result[0].name
        "#,
        "Alice",
    );
}

#[test]
fn cross_backend_parity_prompt_definition() {
    assert_cross_backend_value(
        r#"
        prompt summarize(text) {
            system: "You are concise"
            user: "Summarize: {text}"
        }
        let kind = type(summarize)
        kind
        "#,
        "BuiltIn",
    );
}

#[test]
fn cross_backend_parity_agent_definition() {
    assert_cross_backend_value(
        r#"
        agent researcher(topic) {
            tools: ["search", "read"]
            goal: "Research {topic}"
            max_steps: 5
        }
        let kind = type(researcher)
        kind
        "#,
        "BuiltIn",
    );
}

#[test]
fn cross_backend_parity_test_decorator_metadata() {
    assert_cross_backend_value(
        r#"
        @test
        fn answer() { return 42 }
        answer()
        "#,
        "42",
    );
}

#[test]
fn cross_backend_parity_type_builtin_statement_start() {
    assert_cross_backend_value("type(42)", "Int");
}

#[test]
fn cross_backend_parity_file_import() {
    assert_cross_backend_value(
        r#"
        import "tests/parity/modules/import_helper.fg"
        helper()
        "#,
        "42",
    );
}

#[test]
fn cross_backend_parity_named_file_import() {
    assert_cross_backend_value(
        r#"
        import { answer } from "tests/parity/modules/import_helper.fg"
        answer
        "#,
        "42",
    );
}

#[test]
fn cross_backend_parity_mutable_closure_counter() {
    assert_cross_backend_value(
        r#"
        fn make_counter() {
            let mut count = 0
            return fn() {
                count = count + 1
                return count
            }
        }
        let counter = make_counter()
        let a = counter()
        let b = counter()
        let c = counter()
        [a, b, c]
        "#,
        "[1, 2, 3]",
    );
}

#[test]
fn cross_backend_parity_nested_closure_mutation() {
    assert_cross_backend_value(
        r#"
        fn outer() {
            let mut x = 0
            fn middle() {
                x = x + 10
                fn inner() {
                    x = x + 1
                }
                inner()
            }
            middle()
            return x
        }
        outer()
        "#,
        "11",
    );
}

#[test]
fn cross_backend_parity_sibling_closures_share_state() {
    assert_cross_backend_value(
        r#"
        fn run_pair() {
            let mut n = 0
            let inc = fn() { n = n + 1 }
            let read = fn() { return n }
            inc()
            return read()
        }
        run_pair()
        "#,
        "1",
    );
}

#[test]
fn cross_backend_parity_give_instance_method() {
    assert_cross_backend_value(
        r#"
        thing Person {
            name: String,
            age: Int
        }
        give Person {
            fn greet(it) {
                return "Hi, I'm " + it.name
            }
        }
        let p = Person { name: "Alice", age: 30 }
        p.greet()
        "#,
        "Hi, I'm Alice",
    );
}

#[test]
fn cross_backend_parity_give_static_method() {
    assert_cross_backend_value(
        r#"
        thing Person {
            name: String,
            age: Int
        }
        give Person {
            fn infant(name) {
                return Person { name: name, age: 0 }
            }
        }
        let baby = Person.infant("Bob")
        baby.name
        "#,
        "Bob",
    );
}

#[test]
fn cross_backend_parity_power_satisfies_with_give_methods() {
    assert_cross_backend_value(
        r#"
        thing Robot {
            id: Int
        }
        power Speakable {
            fn speak() -> String
        }
        give Robot {
            fn speak(it) {
                return "Beep " + str(it.id)
            }
        }
        let r = Robot { id: 42 }
        satisfies(r, Speakable)
        "#,
        "true",
    );
}

#[test]
fn cross_backend_parity_struct_defaults() {
    assert_cross_backend_value(
        r#"
        thing Person {
            name: String = "Anonymous",
            age: Int = 0
        }
        let p = Person {}
        p.name + ":" + str(p.age)
        "#,
        "Anonymous:0",
    );
}

#[test]
fn cross_backend_parity_embedded_field_and_method_delegation() {
    assert_cross_backend_value(
        r#"
        thing Engine {
            hp: Int
        }
        thing Car {
            name: String,
            has engine: Engine
        }
        give Engine {
            fn power(it) {
                return str(it.hp) + "hp"
            }
        }
        let c = Car {
            name: "Mustang",
            engine: Engine { hp: 450 }
        }
        str(c.hp) + ":" + c.power()
        "#,
        "450:450hp",
    );
}

#[test]
fn cross_backend_parity_adt_unit_variants() {
    assert_cross_backend_value(
        r#"
        type Color = Red | Green | Blue
        let color = Green
        let mut label = ""
        match color {
            Red => { label = "red" }
            Green => { label = "green" }
            Blue => { label = "blue" }
        }
        label
        "#,
        "green",
    );
}

#[test]
fn cross_backend_parity_adt_constructor_fields() {
    assert_cross_backend_value(
        r#"
        type Shape = Circle(Float) | Rect(Float, Float)
        let shape = Rect(3.0, 4.0)
        let mut area = 0.0
        match shape {
            Circle(r) => { area = r }
            Rect(w, h) => { area = w * h }
        }
        area
        "#,
        "12",
    );
}

#[test]
fn vm_power_missing_method_errors() {
    let program = parse_program(
        r#"
        thing Dog {
            name: String
        }
        power Trainable {
            fn sit() -> String
            fn stay() -> String
        }
        give Dog the power Trainable {
            fn sit(it) {
                return it.name + " sits"
            }
        }
        "#,
    );
    let chunk = compiler::compile_repl(&program).expect("compile error");
    let mut vm = VM::new();
    let err = vm
        .execute(&chunk)
        .expect_err("vm should reject incomplete impl");
    assert!(
        err.message.contains("stay"),
        "expected missing method in error, got: {}",
        err.message
    );
}

#[test]
fn vm_repl_returns_last_non_output_expression() {
    let program = parse_program("1\nprintln(2)\n3");
    let mut vm = VM::new();
    let value = super::run_repl(&mut vm, &program).expect("vm repl error");
    assert_eq!(value.display(&vm.gc), "3");
}

// ---- Phase 3.4 VM builtin tests ----

#[test]
fn vm_first_last() {
    assert_eq!(run_on_vm_value("first([10, 20, 30])"), "10");
    assert_eq!(run_on_vm_value("last([10, 20, 30])"), "30");
    assert_eq!(run_on_vm_value("first([])"), "null");
    assert_eq!(run_on_vm_value("last([])"), "null");
}

#[test]
fn vm_zip() {
    let out = run_on_vm("println(zip([1, 2], [\"a\", \"b\"]))");
    assert_eq!(out, vec!["[[1, a], [2, b]]"]);
}

#[test]
fn vm_flatten() {
    let out = run_on_vm("println(flatten([[1, 2], [3], [4, 5]]))");
    assert_eq!(out, vec!["[1, 2, 3, 4, 5]"]);
}

#[test]
fn vm_chunk() {
    let out = run_on_vm("println(chunk([1, 2, 3, 4, 5], 2))");
    assert_eq!(out, vec!["[[1, 2], [3, 4], [5]]"]);
}

#[test]
fn vm_slice() {
    assert_eq!(run_on_vm_value("slice([10, 20, 30, 40], 1, 3)"), "[20, 30]");
}

#[test]
fn vm_compact() {
    let out = run_on_vm("println(compact([1, null, false, 2, null, 3]))");
    assert_eq!(out, vec!["[1, 2, 3]"]);
}

#[test]
fn vm_partition() {
    let out = run_on_vm("println(partition([1, 2, 3, 4, 5], fn(x) { return x > 3 }))");
    assert_eq!(out, vec!["[[4, 5], [1, 2, 3]]"]);
}

#[test]
fn vm_group_by() {
    let out = run_on_vm(
        r#"let r = group_by(["hi", "hey", "bye"], fn(s) { return first(split(s, "")) })
println(keys(r))"#,
    );
    assert_eq!(out, vec!["[h, b]"]);
}

#[test]
fn vm_sort_by() {
    let out = run_on_vm(
        r#"println(sort_by([{name: "c"}, {name: "a"}, {name: "b"}], fn(x) { return x.name }))"#,
    );
    assert!(out[0].contains("a") && out[0].contains("b") && out[0].contains("c"));
}

#[test]
fn vm_sort_by_mixed_numeric() {
    let out = run_on_vm("println(sort_by([3, 1.5, 2], fn(x) { return x }))");
    assert_eq!(out, vec!["[1.5, 2, 3]"]);
}

#[test]
fn vm_for_each() {
    let out = run_on_vm("let a = [1, 2, 3]\nfor_each(a, fn(x) { println(x * 10) })");
    assert_eq!(out, vec!["10", "20", "30"]);
}

#[test]
fn vm_take_n_skip() {
    assert_eq!(run_on_vm_value("take_n([1, 2, 3, 4, 5], 3)"), "[1, 2, 3]");
    assert_eq!(run_on_vm_value("skip([1, 2, 3, 4, 5], 2)"), "[3, 4, 5]");
}

#[test]
fn vm_frequencies() {
    let out = run_on_vm(r#"println(frequencies(["a", "b", "a", "c", "b", "a"]))"#);
    // VM displays object keys with quotes
    assert!(
        out[0].contains("a")
            && out[0].contains("3")
            && out[0].contains("b")
            && out[0].contains("2")
    );
}

#[test]
fn vm_sample_shuffle() {
    // Just ensure they don't crash; output is nondeterministic
    run_on_vm_value("sample([1, 2, 3])");
    run_on_vm_value("shuffle([1, 2, 3])");
}

#[test]
fn vm_index_of_value_equality() {
    // index_of should use value equality, not display comparison
    assert_eq!(run_on_vm_value("index_of([1, 2, 3], 2)"), "1");
    assert_eq!(run_on_vm_value("index_of([1, 2, 3], 4)"), "-1");
    // Ensure 1 != "1"
    assert_eq!(run_on_vm_value(r#"index_of([1, 2, 3], "1")"#), "-1");
}

#[test]
fn vm_index_of_string() {
    assert_eq!(run_on_vm_value(r#"index_of("hello world", "world")"#), "6");
    assert_eq!(run_on_vm_value(r#"index_of("hello", "xyz")"#), "-1");
}

#[test]
fn vm_last_index_of() {
    assert_eq!(
        run_on_vm_value(r#"last_index_of("hello world hello", "hello")"#),
        "12"
    );
}

#[test]
fn vm_capitalize_title() {
    assert_eq!(run_on_vm_value(r#"capitalize("hello")"#), "Hello");
    assert_eq!(run_on_vm_value(r#"title("hello world")"#), "Hello World");
}

#[test]
fn vm_upper_lower() {
    assert_eq!(run_on_vm_value(r#"upper("hello")"#), "HELLO");
    assert_eq!(run_on_vm_value(r#"lower("HELLO")"#), "hello");
}

#[test]
fn vm_trim() {
    assert_eq!(run_on_vm_value(r#"trim("  hi  ")"#), "hi");
}

#[test]
fn vm_pad_start_end() {
    assert_eq!(run_on_vm_value(r#"pad_start("5", 3, "0")"#), "005");
    assert_eq!(run_on_vm_value(r#"pad_end("5", 3, "0")"#), "500");
}

#[test]
fn vm_repeat_str() {
    assert_eq!(run_on_vm_value(r#"repeat_str("ab", 3)"#), "ababab");
}

#[test]
fn vm_count() {
    assert_eq!(run_on_vm_value(r#"count("banana", "a")"#), "3");
}

#[test]
fn vm_slugify() {
    assert_eq!(
        run_on_vm_value(r#"slugify("Hello World! Test")"#),
        "hello-world-test"
    );
}

#[test]
fn vm_snake_case_camel_case() {
    assert_eq!(
        run_on_vm_value(r#"snake_case("helloWorld")"#),
        "hello_world"
    );
    assert_eq!(
        run_on_vm_value(r#"camel_case("hello_world")"#),
        "helloWorld"
    );
}

#[test]
fn vm_typeof() {
    assert_eq!(run_on_vm_value(r#"typeof(42)"#), "Int");
    assert_eq!(run_on_vm_value(r#"typeof("hi")"#), "String");
    assert_eq!(run_on_vm_value(r#"typeof(true)"#), "Bool");
    assert_eq!(run_on_vm_value(r#"typeof(null)"#), "Null");
}

#[test]
fn vm_substring() {
    assert_eq!(
        run_on_vm_value(r#"substring("hello world", 6, 11)"#),
        "world"
    );
}

#[test]
fn vm_diff_changed() {
    let out = run_on_vm(
        r#"let d = diff({a: 1, b: 2}, {a: 1, b: 3})
println(d.b.from)
println(d.b.to)"#,
    );
    assert_eq!(out, vec!["2", "3"]);
}

#[test]
fn vm_diff_removed() {
    let out = run_on_vm(
        r#"let d = diff({a: 1, b: 2}, {a: 1})
println(d.b.removed)"#,
    );
    assert_eq!(out, vec!["2"]);
}

#[test]
fn vm_diff_added() {
    let out = run_on_vm(
        r#"let d = diff({a: 1}, {a: 1, c: 3})
println(d.c.added)"#,
    );
    assert_eq!(out, vec!["3"]);
}

#[test]
fn vm_diff_equal() {
    assert_eq!(run_on_vm_value("diff({a: 1}, {a: 1})"), "null");
}

#[test]
fn vm_genz_debug() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    // sus outputs to stderr — just verify it doesn't crash and returns the value
    assert_eq!(run_on_vm_value("sus(42)"), "42");
}

#[test]
fn vm_bet_no_cap() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    // bet(true) and no_cap(1, 1) should not crash
    run_on_vm("bet(true)");
    run_on_vm("no_cap(1, 1)");
}

// ----- Language-semantics parity (shared rules in `crate::semantics`) -----

#[test]
fn parity_array_plus_array_concatenates() {
    assert_cross_backend_value("[1, 2] + [3]", "[1, 2, 3]");
    assert_cross_backend_value(
        "let mut xs = [1]\nlet ys = xs\nxs = xs + [2]\nxs += [3]\n[ys, xs]",
        "[[1], [1, 2, 3]]",
    );
}

#[test]
fn parity_array_minus_array_is_type_error() {
    assert_cross_backend_error_contains("[1, 2] - [3]", "cannot apply Sub to Array and Array");
    assert_cross_backend_error_contains("[1, 2] + 3", "cannot apply Add to Array and Int");
}

#[test]
fn parity_index_out_of_bounds_message() {
    assert_cross_backend_error_contains(
        "let a = [1, 2]\na[10]",
        "index out of bounds: index 10 on array of length 2",
    );
    assert_cross_backend_error_contains(
        "let a = [1, 2]\na[-3]",
        "index out of bounds: index -3 on array of length 2",
    );
    assert_cross_backend_error_contains(
        "let mut a = [1, 2]\na[2] = 5\na",
        "index out of bounds: index 2 on array of length 2",
    );
}

#[test]
fn parity_missing_object_key_errors() {
    assert_cross_backend_error_contains("let o = {a: 1}\no[\"b\"]", "key 'b' not found");
}

#[test]
fn parity_string_index_is_invalid() {
    assert_cross_backend_error_contains("\"abc\"[1]", "cannot index String with Int");
}

#[test]
fn parity_index_assign_object_key() {
    assert_cross_backend_value("let mut o = {a: 1}\no[\"b\"] = 2\no.b", "2");
}

#[test]
fn parity_division_by_zero_message() {
    assert_cross_backend_error_contains("1 / 0", "division by zero");
    assert_cross_backend_error_contains("5 % 0", "modulo by zero");
}

#[test]
fn parity_bool_ordering_is_error() {
    assert_cross_backend_error_contains("true < false", "invalid operator for Bool");
}

#[test]
fn parity_yield_is_a_runtime_error_not_dropped() {
    assert_cross_backend_error_contains("yield 1\n3", "yield/emit is not supported yet");
    // Inside a hot function (the eager JIT tier sees it on the first call):
    // the error must surface, never be swallowed by native code.
    assert_cross_backend_error_contains(
        "fn gen(n) {\n    yield n\n    return n\n}\nlet mut i = 0\nwhile i < 50 {\n    gen(i)\n    i = i + 1\n}\n3",
        "yield/emit is not supported yet",
    );
}

// ----- Value semantics: collections are values on both engines -----

#[test]
fn parity_assignment_copies_collections() {
    assert_cross_backend_value(
        "let mut z = [1, 2]\nlet w = z\nz[0] = 9\n[w, z]",
        "[[1, 2], [9, 2]]",
    );
    assert_cross_backend_value(
        "let mut o = {a: 1}\nlet p = o\no.a = 5\n[p.a, o.a]",
        "[1, 5]",
    );
}

#[test]
fn parity_function_arguments_are_copies() {
    assert_cross_backend_value(
        "fn f(a) {\n    let mut b = a\n    b[0] = 100\n    return b\n}\nlet q = [1]\nlet r = f(q)\n[q, r]",
        "[[1], [100]]",
    );
    assert_cross_backend_value(
        "fn setx(o) {\n    o.x = 99\n    return o.x\n}\nlet mut obj = {x: 1}\nlet r = setx(obj)\n[obj.x, r]",
        "[1, 99]",
    );
}

#[test]
fn parity_methods_do_not_mutate_receiver() {
    assert_cross_backend_value(
        "struct Counter { n: Int }\ngive Counter {\n    fn bump(it) {\n        let mut copy = it\n        copy.n = copy.n + 1\n        return copy.n\n    }\n}\nlet mut c = Counter { n: 0 }\nlet a = c.bump()\nlet b = c.bump()\n[a, b, c.n]",
        "[1, 1, 0]",
    );
}

#[test]
fn parity_mut_it_methods_write_the_receiver_back() {
    let counter = "struct Counter { n: Int }\nimpl Counter {\n    fn bump(mut it) {\n        it.n = it.n + 1\n        return it.n\n    }\n}\n";
    assert_cross_backend_value(
        &format!("{counter}let mut c = Counter {{ n: 0 }}\nlet a = c.bump()\nlet b = c.bump()\n[a, b, c.n]"),
        "[1, 2, 2]",
    );
    assert_cross_backend_value(
        &format!("{counter}let mut cs = [Counter {{ n: 0 }}]\nlet mut o = {{ c: Counter {{ n: 5 }} }}\ncs[0].bump()\no.c.bump()\n[cs[0].n, o.c.n]"),
        "[1, 6]",
    );
    assert_cross_backend_error_contains(
        &format!("{counter}let c = Counter {{ n: 0 }}\nc.bump()"),
        "cannot reassign immutable variable 'c'",
    );
    assert_cross_backend_error_contains(
        &format!("{counter}Counter {{ n: 0 }}.bump()"),
        "cannot update a temporary value",
    );
    assert_cross_backend_error_contains(
        "struct P { n: Int }\nimpl P {\n    fn bump(it) {\n        it.n = 1\n    }\n}\nlet mut p = P { n: 0 }\np.bump()",
        "cannot reassign immutable variable 'it'",
    );
}

#[test]
fn parity_index_assign_on_immutable_binding_errors() {
    assert_cross_backend_error_contains(
        "let imm = [1]\nimm[0] = 2\nimm",
        "cannot reassign immutable variable 'imm'",
    );
    assert_cross_backend_error_contains(
        "let o = {a: 1}\no.a = 2\no",
        "cannot reassign immutable variable 'o'",
    );
}

#[test]
fn parity_global_collection_updated_from_function() {
    assert_cross_backend_value(
        "let mut cnt = [0]\nfn bump() {\n    cnt[0] = cnt[0] + 1\n}\nbump()\nbump()\ncnt",
        "[2]",
    );
}

#[test]
fn vm_nested_index_assign_has_value_semantics() {
    // The interpreter only supports `name[i] = v`; the VM also supports
    // nested places and rebuilds each level instead of mutating shared rows.
    assert_eq!(
        run_on_vm_value("let mut g = [[1, 2], [3]]\nlet snap = g\ng[0][1] = 7\n[g, snap]"),
        "[[[1, 7], [3]], [[1, 2], [3]]]"
    );
}

// ----- `return` inside an if-expression returns from the function -----

#[test]
fn parity_return_inside_if_expression_returns_from_function() {
    assert_cross_backend_value(
        "fn g(x) {\n    let y = if x > 0 { return \"pos\" } else { \"neg\" }\n    return \"after \" + y\n}\n[g(1), g(-1)]",
        "[pos, after neg]",
    );
    // Not intercepted by an enclosing try.
    assert_cross_backend_value(
        "fn h() {\n    try {\n        let y = if true { return 1 } else { 2 }\n    } catch e {\n        return -1\n    }\n    return 0\n}\nh()",
        "1",
    );
}

// ----- `check ... between` -----

#[test]
fn parity_check_between_bounds() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    assert_cross_backend_value(
        "let x = 5\ncheck x between 1 && 10\ncheck x between 1 and 10\ncheck x between 1.0 and 10.0\ncheck 2.5 between 1 and 10\ncheck x between 0 - 1 and 2 * 5\n\"ok\"",
        "ok",
    );
    assert_cross_backend_error_contains("let x = 50\ncheck x between 1 and 10\n1", "check failed");
    assert_cross_backend_error_contains("let x = 0\ncheck x between 1 && 10\n1", "check failed");
}

// ----- Call arity and default parameters -----

#[test]
fn parity_default_parameters() {
    assert_cross_backend_value(
        "fn g(a, b = 10) {\n    return a + b\n}\n[g(1), g(1, 2)]",
        "[11, 3]",
    );
    // Defaults may use earlier parameters; an explicit null is kept.
    assert_cross_backend_value(
        "fn h(a, b = a * 2) {\n    return [a, b]\n}\n[h(3), h(3, null)]",
        "[[3, 6], [3, null]]",
    );
    assert_cross_backend_value("let l = fn(x, y = 1) { x + y }\nl(4)", "5");
}

#[test]
fn parity_call_arity_errors() {
    assert_cross_backend_error_contains(
        "fn add(a, b) {\n    return a + b\n}\nadd(1)",
        "fn add expects 2 arguments, got 1",
    );
    assert_cross_backend_error_contains(
        "fn add(a, b) {\n    return a + b\n}\nadd(1, 2, 3)",
        "fn add expects 2 arguments, got 3",
    );
    assert_cross_backend_error_contains(
        "fn g(a, b = 1) {\n    return a\n}\ng()",
        "fn g expects at least 1 argument, got 0",
    );
    assert_cross_backend_error_contains(
        "let l = fn(x) { x }\nl(1, 2)",
        "fn expects 1 argument, got 2",
    );
    // Arity errors are catchable.
    assert_cross_backend_value(
        "fn add(a, b) {\n    return a + b\n}\nlet mut m = \"\"\ntry {\n    add(1)\n} catch e {\n    m = e.message\n}\nm",
        "fn add expects 2 arguments, got 1",
    );
}

#[test]
fn parity_callbacks_from_builtins_are_lenient() {
    // Builtins may pass fewer or more arguments than a callback declares.
    assert_cross_backend_value("map([1, 2], fn(x, i) { return x })", "[1, 2]");
    assert_cross_backend_value("reduce([1, 2, 3], 0, fn(acc, x) { acc + x })", "6");
    assert_cross_backend_value("filter([1, 2, 3], fn(x) { x > 1 })", "[2, 3]");
}

#[test]
fn parity_builtin_arity_comes_from_the_registry() {
    assert_cross_backend_error_contains("len([1], [2])", "len() expects 1 argument, got 2");
    assert_cross_backend_error_contains("upper()", "upper() expects 1 argument, got 0");
    assert_cross_backend_value("upper(\"ab\") + lower(\"CD\") + trim(\"  x \")", "ABcdx");
}

// ----- Concurrency and modules -----

#[test]
fn parity_for_loop_over_channel() {
    assert_cross_backend_value(
        "let ch = channel()\nsend(ch, 1)\nsend(ch, 2)\nclose(ch)\nlet mut got = []\nfor m in ch {\n    got = push(got, m)\n}\ngot",
        "[1, 2]",
    );
    // `break` leaves the remaining values in the channel.
    assert_cross_backend_value(
        "let ch = channel()\nsend(ch, 1)\nsend(ch, 2)\nsend(ch, 3)\nclose(ch)\nfor m in ch {\n    break\n}\nreceive(ch)",
        "2",
    );
}

#[test]
fn parity_spawn_sees_top_level_functions_and_globals() {
    assert_cross_backend_value(
        "fn w() {\n    return 42\n}\nlet h = spawn { w() }\nawait h",
        "42",
    );
    assert_cross_backend_value(
        "let base = 10\nfn add(x) {\n    return x + base\n}\nlet h = spawn { add(5) }\nawait h",
        "15",
    );
    // A captured recursive lambda survives the transfer.
    assert_cross_backend_value(
        "let fact = fn(n) {\n    if n <= 1 {\n        return 1\n    }\n    return n * fact(n - 1)\n}\nlet h = spawn { fact(5) }\nawait h",
        "120",
    );
}

#[test]
fn parity_stdlib_modules_exist_on_both_engines() {
    assert_cross_backend_value(
        "[type(npc), type(url), type(toml), type(ws), type(io.args()), type(npc.first_name())]",
        "[Object, Object, Object, Object, Array, String]",
    );
}

#[test]
fn parity_check_statement_is_enforced() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    assert_cross_backend_error_contains(
        "let name = \"\"\ncheck name is not empty\n1",
        "check failed",
    );
    assert_cross_backend_value("let s = \"hi\"\ncheck s is not empty\ns", "hi");
}

#[test]
fn parity_immutable_reassign_is_catchable() {
    assert_cross_backend_value(
        "let mut caught = false\ntry {\n    let x = 1\n    x = 2\n} catch e {\n    caught = true\n}\ncaught",
        "true",
    );
}

#[test]
fn parity_native_callers_observe_errors_before_outer_try() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    // yolo/assert_throws swallow errors from the closure they call; an
    // enclosing try must not intercept them first.
    assert_cross_backend_value(
        "let mut out = \"none\"\ntry {\n    let r = yolo(fn() { return 1 / 0 })\n    assert_throws(fn() { return 1 / 0 })\n    out = \"swallowed\"\n} catch e {\n    out = \"caught\"\n}\nout",
        "swallowed",
    );
    // ...while errors that no native caller handles still reach the try.
    assert_cross_backend_value(
        "let mut out = \"none\"\ntry {\n    map([1, 0], fn(x) { return 1 / x })\n} catch e {\n    out = \"caught\"\n}\nout",
        "caught",
    );
}

#[test]
fn parity_import_missing_name_errors() {
    assert_cross_backend_error_contains(
        "import { nope } from \"tests/parity/modules/private_helper.fg\"\n1",
        "does not export 'nope'",
    );
}

#[test]
fn parity_import_does_not_leak_private_names() {
    assert_cross_backend_error_contains(
        "import { visible } from \"tests/parity/modules/private_helper.fg\"\nhidden_helper()",
        "undefined variable: 'hidden_helper'",
    );
}

#[test]
fn parity_option_truthiness() {
    assert_cross_backend_value("[!!Some(0), !!None]", "[true, false]");
}

#[test]
fn parity_match_on_result_constructors() {
    assert_cross_backend_value(
        "let r = Ok(41)\nlet mut out = 0\nmatch r {\n    Ok(v) => out = v + 1\n    Err(e) => out = -1\n}\nout",
        "42",
    );
}

#[test]
fn vm_unsupported_constructs_are_rejected_not_dropped() {
    // `break` outside a loop used to compile to a silent no-op.
    let program = parse_program("break\n");
    let err = compiler::compile(&program).expect_err("must be rejected");
    assert!(err.is_unsupported(), "{}", err.message);
}

#[test]
fn vm_many_try_blocks_reuse_registers() {
    // Each top-level try/catch used to leak its catch register, so large
    // programs hit the 255-register limit.
    let mut source = String::from("let mut n = 0\n");
    for _ in 0..300 {
        source.push_str("try {\n    let t = n + 1\n    n = t\n} catch e {\n    n = -1\n}\n");
    }
    source.push_str("n\n");
    assert_eq!(run_on_vm_value(&source), "300");
}

// ----- Builtin registry: one source of truth for both engines -----

#[test]
fn registry_globals_and_modules_exist_on_both_engines() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    use crate::interpreter::Value as IV;
    let interp = Interpreter::new();
    let vm = VM::new();
    let mut missing = Vec::new();
    for builtin in crate::builtins_registry::GLOBALS {
        if interp.env.get(builtin.name).is_none() {
            missing.push(format!("interpreter global {}", builtin.name));
        }
        if !vm.globals.contains_key(builtin.name) {
            missing.push(format!("vm global {}", builtin.name));
        }
    }
    for module in crate::builtins_registry::modules() {
        let IV::Object(expected) = (module.create)() else {
            panic!("module {} is not an object", module.name);
        };
        let expected: Vec<String> = expected.keys().cloned().collect();
        match interp.env.get(module.name) {
            Some(IV::Object(members)) => {
                let keys: Vec<String> = members.keys().cloned().collect();
                if keys != expected {
                    missing.push(format!("interpreter module {} members differ", module.name));
                }
            }
            _ => missing.push(format!("interpreter module {}", module.name)),
        }
        let vm_members = vm
            .globals
            .get(module.name)
            .and_then(|v| v.as_obj())
            .and_then(|r| vm.gc.get(r))
            .and_then(|o| match &o.kind {
                crate::vm::value::ObjKind::Object(map) => {
                    Some(map.keys().cloned().collect::<Vec<_>>())
                }
                _ => None,
            });
        match vm_members {
            Some(keys) => {
                for key in &expected {
                    if !keys.contains(key) {
                        missing.push(format!("vm {}.{}", module.name, key));
                    }
                }
            }
            None => missing.push(format!("vm module {}", module.name)),
        }
    }
    assert!(
        missing.is_empty(),
        "registry entries missing: {:?}",
        missing
    );
}

/// `eprint`/`eprintln` write to the thread's stdio capture as stderr on
/// both engines (V2 finding 25), also from a spawned task.
#[test]
fn eprintln_goes_to_the_captured_stderr_on_both_engines() {
    use crate::runtime::stdio::{capture, Stream};
    let source = "println(\"out\")\neprintln(\"err:\", 1, [2])\neprint(\"a\", \"b\")\neprint(\"\\n\")\nlet t = spawn { eprintln(\"from task\") }\nawait t\n";
    let program = parse_program(source);
    for engine in ["interp", "vm"] {
        let guard = capture(1 << 16);
        if engine == "interp" {
            Interpreter::new().run(&program).expect("interpreter error");
        } else {
            let chunk = compiler::compile(&program).expect("compile error");
            VM::new().execute(&chunk).expect("vm error");
        }
        let captured = guard.finish();
        assert_eq!(captured.text(Stream::Stdout), "out\n", "{engine}");
        assert_eq!(
            captured.text(Stream::Stderr),
            "err: 1 [2]\na b\nfrom task\n",
            "{engine}"
        );
    }
}
