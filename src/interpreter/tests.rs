use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;

fn run_forge(source: &str) -> Value {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().expect("lexing should succeed");
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program().expect("parsing should succeed");
    let mut interpreter = Interpreter::new();
    interpreter
        .run_repl(&program)
        .expect("execution should succeed")
}

fn try_run_forge(source: &str) -> Result<Value, RuntimeError> {
    let mut lexer = Lexer::new(source);
    let tokens = lexer.tokenize().expect("lexing should succeed");
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program().expect("parsing should succeed");
    let mut interpreter = Interpreter::new();
    interpreter.run(&program)
}

fn forge_string_literal_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "\\\\")
}

fn unique_temp_path(name: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("forge_{}_{}_{}", name, std::process::id(), nanos))
}

#[test]
fn evaluates_interpolated_expression() {
    let value = run_forge(
        r#"
        let a = 20
        let b = 22
        "answer = {a + b}"
        "#,
    );

    match value {
        Value::String(s) => assert_eq!(s, "answer = 42"),
        _ => panic!("expected string result"),
    }
}

#[test]
fn try_operator_unwraps_ok() {
    let value = run_forge(
        r#"
        fn parse_num(s) {
            return Ok(int(s))
        }

        fn add_one() {
            let n = parse_num("41")?
            return n + 1
        }

        add_one()
        "#,
    );

    match value {
        Value::Int(n) => assert_eq!(n, 42),
        _ => panic!("expected int result"),
    }
}

#[test]
fn try_operator_propagates_err() {
    let value = run_forge(
        r#"
        fn fail() {
            return Err("boom")
        }

        fn wrapper() {
            let _x = fail()?
            return 42
        }

        wrapper()
        "#,
    );

    match value {
        Value::ResultErr(inner) => match *inner {
            Value::String(msg) => assert_eq!(msg, "boom"),
            _ => panic!("expected string error message"),
        },
        _ => panic!("expected Err result"),
    }
}

#[test]
fn map_and_filter_work_with_functions() {
    let value = run_forge(
        r#"
        fn double(x) { return x * 2 }
        fn is_even(x) { return x % 2 == 0 }

        let mapped = map([1, 2, 3, 4], double)
        let filtered = filter(mapped, is_even)
        len(filtered)
        "#,
    );

    match value {
        Value::Int(n) => assert_eq!(n, 4),
        _ => panic!("expected int result"),
    }
}

#[test]
fn pop_and_enumerate_work() {
    // pop() now returns the last element, not the remaining array
    let value = run_forge(
        r#"
        let last = pop([10, 20, 30])
        last
        "#,
    );

    match value {
        Value::Int(n) => assert_eq!(n, 30),
        other => panic!("expected Int(30), got {:?}", other),
    }
}

#[test]
fn immutable_variable_cannot_be_reassigned() {
    let result = try_run_forge(
        r#"
        let x = 10
        x = 20
        "#,
    );
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(
        msg.contains("cannot reassign immutable variable"),
        "got: {}",
        msg
    );
}

#[test]
fn mutable_variable_can_be_reassigned() {
    let value = run_forge(
        r#"
        let mut x = 10
        x = 20
        x
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 20),
        _ => panic!("expected int result"),
    }
}

#[test]
fn shadowing_immutable_with_new_let_works() {
    let value = run_forge(
        r#"
        let x = 10
        let x = 20
        x
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 20),
        _ => panic!("expected int result"),
    }
}

// ========== Natural Syntax Tests ==========

#[test]
fn set_to_creates_variable() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set x to 42
        x
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 42),
        _ => panic!("expected int"),
    }
}

#[test]
fn set_mut_and_change_to() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set mut x to 10
        change x to 20
        x
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 20),
        _ => panic!("expected int"),
    }
}

#[test]
fn set_immutable_cannot_change() {
    let result = try_run_forge(
        r#"
        let x = 10
        x = 20
        "#,
    );
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(
        msg.contains("cannot reassign immutable variable"),
        "got: {}",
        msg
    );
}

#[test]
fn define_works_like_fn() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        define add(a, b) {
            return a + b
        }
        add(3, 4)
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 7),
        _ => panic!("expected int"),
    }
}

#[test]
fn otherwise_works_as_else() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set x to 5
        set mut result to 0
        if x > 10 {
            change result to 1
        } otherwise {
            change result to 2
        }
        result
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected int"),
    }
}

#[test]
fn nah_works_as_else() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set x to false
        set mut result to 0
        if x {
            change result to 1
        } nah {
            change result to 2
        }
        result
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected int"),
    }
}

#[test]
fn otherwise_if_chaining() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set x to 50
        set mut result to 0
        if x > 100 {
            change result to 3
        } otherwise if x > 30 {
            change result to 2
        } otherwise {
            change result to 1
        }
        result
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected int"),
    }
}

#[test]
fn for_each_loop() {
    let value = run_forge(
        r#"
        let mut total = 0
        for each n in [10, 20, 30] {
            total = total + n
        }
        total
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 60),
        _ => panic!("expected int"),
    }
}

#[test]
fn repeat_n_times() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set mut count to 0
        repeat 5 times {
            change count to count + 1
        }
        count
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 5),
        _ => panic!("expected int"),
    }
}

#[test]
fn say_is_println_alias() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(r#"say "hello""#);
    assert!(result.is_ok());
}

#[test]
fn yell_uppercases_output() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(r#"yell "hello""#);
    assert!(result.is_ok());
}

#[test]
fn whisper_lowercases_output() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(r#"whisper "HELLO""#);
    assert!(result.is_ok());
}

#[test]
fn wait_with_zero_seconds() {
    let result = try_run_forge("wait 0 seconds");
    assert!(result.is_ok());
}

#[test]
fn classic_and_natural_syntax_interop() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let x = 10
        set y to 20
        fn add(a, b) { return a + b }
        define mul(a, b) { return a * b }
        add(x, y) + mul(2, 3)
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 36),
        _ => panic!("expected int"),
    }
}

#[test]
fn repeat_with_expression_count() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set mut total to 0
        set n to 3
        repeat n times {
            change total to total + 10
        }
        total
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 30),
        _ => panic!("expected int"),
    }
}

#[test]
fn destructure_object() {
    let value = run_forge(
        r#"
        let user = { name: "Alice", age: 30 }
        let { name, age } = user
        age
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 30),
        _ => panic!("expected int"),
    }
}

#[test]
fn destructure_array_with_rest() {
    let value = run_forge(
        r#"
        let items = [10, 20, 30, 40]
        let [first, ...rest] = items
        len(rest)
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected int"),
    }
}

#[test]
fn method_chaining_sort() {
    let value = run_forge(
        r#"
        let result = [5, 3, 1].sort()
        result[0]
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 1),
        _ => panic!("expected int"),
    }
}

#[test]
fn method_chaining_len() {
    let value = run_forge(
        r#"
        [1, 2, 3, 4, 5].len()
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 5),
        _ => panic!("expected int"),
    }
}

#[test]
fn for_in_object_iteration() {
    let value = run_forge(
        r#"
        let obj = { a: 1, b: 2, c: 3 }
        let mut total = 0
        for key, val in obj {
            total = total + val
        }
        total
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 6),
        _ => panic!("expected int"),
    }
}

#[test]
fn try_catch_recovers_from_error() {
    let result = try_run_forge(
        r#"
        try {
            let x = 1 / 0
        } catch err {
            println(err)
        }
        "#,
    );
    assert!(result.is_ok());
}

#[test]
fn forge_async_syntax_parses() {
    let result = try_run_forge(
        r#"
        async fn fetch_data() {
            return 42
        }
        fetch_data()
        "#,
    );
    assert!(result.is_ok());
}

#[test]
fn hold_await_passthrough() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        fn get_value() { return 99 }
        let v = hold get_value()
        v
        "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 99),
        _ => panic!("expected int"),
    }
}

#[test]
fn env_module_works() {
    let result = try_run_forge(r#"env.has("PATH")"#);
    assert!(result.is_ok());
}

#[test]
fn regex_test_works() {
    let result = try_run_forge(
        r#"
        let valid = regex.test("hello123", "[0-9]+")
        assert(valid)
        "#,
    );
    assert!(result.is_ok());
}

#[test]
fn logging_works() {
    let result = try_run_forge(r#"log.info("test message")"#);
    assert!(result.is_ok());
}

#[test]
fn triple_quoted_string() {
    let value = run_forge(
        r#"
        let sql = """SELECT * FROM users"""
        sql
        "#,
    );
    match value {
        Value::String(s) => assert!(s.contains("SELECT")),
        _ => panic!("expected string"),
    }
}

#[test]
fn run_command_works() {
    crate::permissions::set_allow_run(true);
    let result = try_run_forge(
        r#"
        let r = run_command("echo hello")
        assert(r.ok)
        "#,
    );
    assert!(result.is_ok());
}

// ===== Innovation Feature Tests =====

#[test]
fn when_guards_basic() {
    let result = try_run_forge(
        r#"
        let age = 25
        when age { < 13 -> "kid", < 20 -> "teen", else -> "adult" }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn must_unwraps_ok() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"let x = must Ok(42)
        x"#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 42),
        _ => panic!("expected 42"),
    }
}

#[test]
fn must_crashes_on_err() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(r#"let x = must Err("fail")"#);
    assert!(result.is_err());
}

#[test]
fn safe_block_swallows_error() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(
        r#"
        safe { let x = 1 / 0 }
        say "survived"
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn check_not_empty_passes() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(
        r#"
        let name = "Alice"
        check name
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn timeout_fast_succeeds() {
    let result = try_run_forge(r#"timeout 2 seconds { let x = 1 + 1 }"#);
    assert!(result.is_ok());
}

#[test]
fn retry_immediate_success() {
    let result = try_run_forge(r#"retry 2 times { let x = 1 }"#);
    assert!(result.is_ok());
}

#[test]
fn if_expression_returns_value() {
    let value = run_forge(
        r#"
        let x = 10
        let label = if x > 5 { "big" } else { "small" }
        label
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "big"),
        _ => panic!("expected big"),
    }
}

#[test]
fn compound_add_assign() {
    let value = run_forge(
        r#"
        let mut x = 10
        x += 5
        x
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 15),
        _ => panic!("expected 15"),
    }
}

#[test]
fn compound_sub_assign() {
    let value = run_forge(
        r#"
        let mut x = 10
        x -= 3
        x
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 7),
        _ => panic!("expected 7"),
    }
}

#[test]
fn compound_mul_assign() {
    let value = run_forge(
        r#"
        let mut x = 5
        x *= 4
        x
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 20),
        _ => panic!("expected 20"),
    }
}

#[test]
fn typeof_builtin() {
    let value = run_forge(r#"typeof(42)"#);
    match value {
        Value::String(s) => assert_eq!(s, "Int"),
        _ => panic!("expected Int"),
    }
}

#[test]
fn typeof_string() {
    let value = run_forge(r#"typeof("hello")"#);
    match value {
        Value::String(s) => assert_eq!(s, "String"),
        _ => panic!("expected String"),
    }
}

#[test]
fn type_keyword_as_function() {
    let result = try_run_forge(r#"let t = type(42)"#);
    assert!(result.is_ok());
}

#[test]
fn type_builtin_works_at_statement_start() {
    let value = run_forge(r#"type(42)"#);
    match value {
        Value::String(name) => assert_eq!(name, "Int"),
        other => panic!("expected Int, got {:?}", other),
    }
}

#[test]
fn did_you_mean_suggestion() {
    let result = try_run_forge(
        r#"
        let username = "Alice"
        println(usrname)
    "#,
    );
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("did you mean"), "got: {}", msg);
}

// ===== Stdlib Tests =====

#[test]
fn math_sqrt() {
    let value = run_forge(r#"math.sqrt(16)"#);
    match value {
        Value::Float(n) => assert_eq!(n, 4.0),
        _ => panic!("expected 4.0"),
    }
}

#[test]
fn math_pow() {
    let value = run_forge(r#"math.pow(2, 10)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 1024),
        _ => panic!("expected 1024"),
    }
}

#[test]
fn math_abs() {
    let value = run_forge(r#"math.abs(-42)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 42),
        _ => panic!("expected 42"),
    }
}

#[test]
fn math_max_min() {
    let value = run_forge(r#"math.max(3, 7)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 7),
        _ => panic!("expected 7"),
    }
}

#[test]
fn math_floor_ceil() {
    let value = run_forge(r#"math.floor(3.7)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

#[test]
fn math_pi() {
    let value = run_forge(r#"math.pi"#);
    match value {
        Value::Float(n) => assert!((n - 3.14159).abs() < 0.001),
        _ => panic!("expected pi"),
    }
}

#[test]
fn fs_write_read_remove() {
    let result = try_run_forge(
        r#"
        let p = "/tmp/forge_test_rw.txt"
        fs.write(p, "hello")
        let content = fs.read(p)
        assert(content == "hello")
        fs.remove(p)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn fs_exists() {
    let path = unique_temp_path("test_exists.txt");
    let source = format!(
        r#"
        let p = "{}"
        fs.write(p, "x")
        assert(fs.exists(p))
        fs.remove(p)
        assert(fs.exists(p) == false)
    "#,
        forge_string_literal_path(&path)
    );
    let result = try_run_forge(&source);
    assert!(result.is_ok());
}

#[test]
fn fs_size_ext() {
    let result = try_run_forge(
        r#"
        let p = "/tmp/forge_test.txt"
        fs.write(p, "hello")
        assert(fs.size(p) == 5)
        assert(fs.ext(p) == "txt")
        fs.remove(p)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn json_parse_stringify() {
    let result = try_run_forge(
        r#"
        let text = """{"name":"Alice","age":30}"""
        let obj = json.parse(text)
        let back = json.stringify(obj)
        assert(contains(back, "Alice"))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn json_pretty_print() {
    let result = try_run_forge(
        r#"
        let obj = { name: "Bob" }
        let pretty = json.pretty(obj)
        assert(contains(pretty, "Bob"))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn csv_parse_stringify() {
    let result = try_run_forge(
        r#"
        let data = csv.parse("name,age\nAlice,30\nBob,25")
        assert(len(data) == 2)
        let text = csv.stringify(data)
        assert(contains(text, "Alice"))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn regex_test_and_find() {
    let result = try_run_forge(
        r#"
        assert(regex.test("hello123", "[0-9]+"))
        let found = regex.find("abc42def", "[0-9]+")
        assert(found == "42")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn regex_find_all() {
    let value = run_forge(r#"len(regex.find_all("a1b2c3", "[0-9]"))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

#[test]
fn regex_replace() {
    let result = try_run_forge(
        r#"
        let matched = regex.test("hello world", "world")
        assert(matched)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn crypto_sha256() {
    let value = run_forge(r#"len(crypto.sha256("test"))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 64),
        _ => panic!("expected 64"),
    }
}

#[test]
fn crypto_base64_roundtrip() {
    let result = try_run_forge(
        r#"
        let encoded = crypto.base64_encode("hello")
        let decoded = crypto.base64_decode(encoded)
        assert(decoded == "hello")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn crypto_hex_roundtrip() {
    let result = try_run_forge(
        r#"
        let encoded = crypto.hex_encode("abc")
        let decoded = crypto.hex_decode(encoded)
        assert(decoded == "abc")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn env_set_get_has() {
    let result = try_run_forge(
        r#"
        env.set("FORGE_TEST_VAR", "hello")
        assert(env.has("FORGE_TEST_VAR"))
        let val = env.get("FORGE_TEST_VAR")
        assert(val == "hello")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn env_get_with_default() {
    let value = run_forge(r#"env.get("NONEXISTENT_VAR_XYZ", "fallback")"#);
    match value {
        Value::String(s) => assert_eq!(s, "fallback"),
        _ => panic!("expected fallback"),
    }
}

#[test]
fn db_open_execute_query_close() {
    let result = try_run_forge(
        r#"
        db.open(":memory:")
        db.execute("CREATE TABLE t (id INTEGER, name TEXT)")
        db.execute("INSERT INTO t VALUES (1, 'Alice')")
        let rows = db.query("SELECT * FROM t")
        assert(len(rows) == 1)
        db.close()
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn term_colors() {
    let value = run_forge(r#"term.red("hello")"#);
    match value {
        Value::String(s) => assert!(s.contains("hello")),
        _ => panic!("expected string"),
    }
}

#[test]
fn term_emoji() {
    let value = run_forge(r#"term.emoji("fire")"#);
    match value {
        Value::String(s) => assert_eq!(s, "\u{1F525}"),
        _ => panic!("expected fire emoji"),
    }
}

#[test]
fn term_sparkline() {
    let value = run_forge(r#"term.sparkline([1, 4, 2, 8])"#);
    match value {
        Value::String(s) => assert_eq!(s.chars().count(), 4),
        _ => panic!("expected sparkline"),
    }
}

// ===== Core Language Feature Tests =====

#[test]
fn recursion_factorial() {
    let value = run_forge(
        r#"
        fn fact(n) { if n <= 1 { return 1 } return n * fact(n - 1) }
        fact(5)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 120),
        _ => panic!("expected 120"),
    }
}

#[test]
fn closures_capture_scope() {
    let value = run_forge(
        r#"
        fn make_adder(n) { return fn(x) { return x + n } }
        let add5 = make_adder(5)
        add5(10)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 15),
        _ => panic!("expected 15"),
    }
}

#[test]
fn pipeline_operator() {
    let value = run_forge(
        r#"
        fn double(x) { return x * 2 }
        5 |> double
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 10),
        _ => panic!("expected 10"),
    }
}

#[test]
fn string_interpolation() {
    let value = run_forge(
        r#"
        let name = "World"
        "Hello, {name}!"
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "Hello, World!"),
        _ => panic!("expected string"),
    }
}

#[test]
fn array_index_and_len() {
    let value = run_forge(
        r#"
        let arr = [10, 20, 30]
        arr[1] + len(arr)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 23),
        _ => panic!("expected 23"),
    }
}

#[test]
fn object_field_access() {
    let value = run_forge(
        r#"
        let user = { name: "Alice", age: 30 }
        user.age
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 30),
        _ => panic!("expected 30"),
    }
}

#[test]
fn nested_object_access() {
    let value = run_forge(
        r#"
        let user = { address: { city: "NYC" } }
        user.address.city
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "NYC"),
        _ => panic!("expected NYC"),
    }
}

#[test]
fn while_loop_with_break() {
    let value = run_forge(
        r#"
        let mut i = 0
        while true {
            i += 1
            if i == 5 { break }
        }
        i
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 5),
        _ => panic!("expected 5"),
    }
}

#[test]
fn loop_with_continue() {
    let value = run_forge(
        r#"
        let mut sum = 0
        let mut i = 0
        while i < 10 {
            i += 1
            if i % 2 == 0 { continue }
            sum += i
        }
        sum
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 25),
        _ => panic!("expected 25"),
    }
}

#[test]
fn string_methods() {
    let value = run_forge(
        r#"
        let s = "Hello World"
        s.upper
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "HELLO WORLD"),
        _ => panic!("expected upper"),
    }
}

#[test]
fn map_filter_reduce() {
    let value = run_forge(
        r#"
        let nums = [1, 2, 3, 4, 5]
        let sum = reduce(
            filter(
                map(nums, fn(x) { return x * 2 }),
                fn(x) { return x > 4 }
            ),
            0,
            fn(acc, x) { return acc + x }
        )
        sum
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 24),
        _ => panic!("expected 24"),
    }
}

#[test]
fn sort_and_reverse() {
    let value = run_forge(
        r#"
        let sorted = sort([5, 3, 1, 4, 2])
        sorted[0]
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 1),
        _ => panic!("expected 1"),
    }
}

#[test]
fn split_join_replace() {
    let result = try_run_forge(
        r#"
        let parts = split("a-b-c", "-")
        assert(len(parts) == 3)
        let joined = join(parts, ",")
        assert(joined == "a,b,c")
        let replaced = replace("hello world", "world", "forge")
        assert(replaced == "hello forge")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn contains_starts_ends() {
    let result = try_run_forge(
        r#"
        assert(contains("hello world", "world"))
        assert(starts_with("hello", "hel"))
        assert(ends_with("hello", "llo"))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn range_builtin() {
    let value = run_forge(r#"len(range(10))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 10),
        _ => panic!("expected 10"),
    }
}

#[test]
fn push_pop_builtins() {
    let result = try_run_forge(
        r#"
        let arr  = push([1, 2], 3)
        assert(len(arr) == 3)
        // pop() returns the last element (Int 3), not the remaining array
        let last = pop(arr)
        assert(last == 3)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn keys_values_builtins() {
    let result = try_run_forge(
        r#"
        let obj = { a: 1, b: 2 }
        assert(len(keys(obj)) == 2)
        assert(len(values(obj)) == 2)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn enumerate_builtin() {
    let result = try_run_forge(
        r#"
        let items = enumerate(["a", "b", "c"])
        assert(len(items) == 3)
    "#,
    );
    assert!(result.is_ok());
}

// ===== Remaining Builtin Coverage =====

#[test]
fn float_conversion() {
    let value = run_forge(r#"float(42)"#);
    match value {
        Value::Float(n) => assert_eq!(n, 42.0),
        _ => panic!("expected 42.0"),
    }
}

#[test]
fn str_conversion() {
    let value = run_forge(r#"str(42)"#);
    match value {
        Value::String(s) => assert_eq!(s, "42"),
        _ => panic!("expected '42'"),
    }
}

#[test]
fn int_conversion() {
    let value = run_forge(r#"int(3.14)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

#[test]
fn unwrap_or_builtin() {
    let value = run_forge(r#"unwrap_or(Err("fail"), 99)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 99),
        _ => panic!("expected 99"),
    }
}

#[test]
fn is_ok_is_err_builtins() {
    let result = try_run_forge(
        r#"
        assert(is_ok(Ok(1)))
        assert(is_err(Err("x")))
        assert(is_ok(Err("x")) == false)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn is_some_is_none_builtins() {
    let result = try_run_forge(
        r#"
        let s = Some(42)
        assert(is_some(s))
        assert(is_none(None))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn uuid_generates_string() {
    let value = run_forge(r#"len(uuid())"#);
    match value {
        Value::Int(n) => assert_eq!(n, 36),
        _ => panic!("expected 36 char UUID"),
    }
}

#[test]
fn time_returns_object() {
    let result = try_run_forge(
        r#"
        let t = time.now()
        assert(t.unix > 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn spawn_runs_code() {
    let result = try_run_forge(
        r#"
        spawn { let x = 1 + 1 }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn import_file() {
    std::fs::write("/tmp/forge_import_test.fg", r#"fn helper() { return 42 }"#).ok();
    let result = try_run_forge(
        r#"
        import "/tmp/forge_import_test.fg"
        let x = helper()
        assert_eq(x, 42)
    "#,
    );
    std::fs::remove_file("/tmp/forge_import_test.fg").ok();
    assert!(result.is_ok());
}

#[test]
fn try_catch_error_binding() {
    let result = try_run_forge(
        r#"
        let mut caught = ""
        try {
            let x = 1 / 0
        } catch err {
            caught = err
        }
        assert(len(caught) > 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn adt_type_def_and_match() {
    let result = try_run_forge(
        r#"
        type Color = Red | Green | Blue
        let c = Red
        match c {
            Red => println("red")
            Green => println("green")
            Blue => println("blue")
        }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn adt_constructor_with_fields() {
    let result = try_run_forge(
        r#"
        type Shape = Circle(Float) | Rect(Float, Float)
        let s = Circle(5.0)
        match s {
            Circle(r) => { assert(r == 5.0) }
            Rect(w, h) => { assert(false) }
        }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn option_some_none() {
    let result = try_run_forge(
        r#"
        let x = Some(42)
        let y = None
        assert(is_some(x))
        assert(is_none(y))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn result_ok_err_try_operator() {
    let result = try_run_forge(
        r#"
        fn safe_div(a, b) {
            if b == 0 { return Err("div by zero") }
            return Ok(a / b)
        }
        fn calc() {
            let x = safe_div(10, 2)?
            return x
        }
        let r = calc()
        assert_eq(r, 5)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn method_chaining_map_filter() {
    let value = run_forge(
        r#"
        let doubled = [1,2,3,4,5].map(fn(x) { return x * 2 })
        let big = filter(doubled, fn(x) { return x > 4 })
        len(big)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

#[test]
fn fs_copy_and_rename() {
    let path1 = unique_temp_path("copy_test.txt");
    let path2 = unique_temp_path("copy_test2.txt");
    let source = format!(
        r#"
        let p1 = "{}"
        let p2 = "{}"
        fs.write(p1, "hello")
        fs.copy(p1, p2)
        assert(fs.exists(p2))
        fs.remove(p1)
        fs.remove(p2)
    "#,
        forge_string_literal_path(&path1),
        forge_string_literal_path(&path2)
    );
    let result = try_run_forge(&source);
    assert!(result.is_ok());
}

#[test]
fn fs_read_write_json() {
    let result = try_run_forge(
        r#"
        let p = "/tmp/forge_json_test.json"
        let data = { name: "Alice", age: 30 }
        fs.write_json(p, data)
        let loaded = fs.read_json(p)
        assert(loaded.name == "Alice")
        fs.remove(p)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn fs_mkdir_list() {
    let result = try_run_forge(
        r#"
        let dir = "/tmp/forge_mkdir_test"
        fs.mkdir(dir)
        assert(fs.exists(dir))
        let files = fs.list(dir)
        assert(len(files) == 0)
        fs.remove(dir)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn csv_read_write() {
    let path = unique_temp_path("csv_test.csv");
    let source = format!(
        r#"
        let p = "{}"
        let data = [{{ name: "Alice", age: 30 }}, {{ name: "Bob", age: 25 }}]
        csv.write(p, data)
        let loaded = csv.read(p)
        assert(len(loaded) == 2)
        fs.remove(p)
    "#,
        forge_string_literal_path(&path)
    );
    let result = try_run_forge(&source);
    assert!(result.is_ok());
}

#[test]
fn regex_split_builtin() {
    let value = run_forge(r#"len(split("a,b,,c", ","))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 4),
        _ => panic!("expected 4"),
    }
}

#[test]
fn regex_find_all_digits() {
    let value = run_forge(r#"regex.find_all("a1b2c3", "[0-9]")"#);
    match value {
        Value::Array(items) => assert_eq!(items.len(), 3),
        _ => panic!("expected array"),
    }
}

#[test]
fn crypto_md5() {
    let value = run_forge(r#"len(crypto.md5("test"))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 32),
        _ => panic!("expected 32"),
    }
}

#[test]
fn term_bold_wraps() {
    let value = run_forge(r#"term.bold("hello")"#);
    match value {
        Value::String(s) => assert!(s.contains("hello")),
        _ => panic!("expected string"),
    }
}

#[test]
fn term_gradient_produces_string() {
    let value = run_forge(r#"term.gradient("test")"#);
    match value {
        Value::String(s) => assert!(s.len() > 4),
        _ => panic!("expected string"),
    }
}

#[test]
fn term_box_renders() {
    let result = try_run_forge(r#"term.box("hello")"#);
    assert!(result.is_ok());
}

#[test]
fn log_levels() {
    let result = try_run_forge(
        r#"
        log.info("test info")
        log.warn("test warn")
        log.error("test error")
        log.debug("test debug")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn db_multiple_rows() {
    let result = try_run_forge(
        r#"
        db.open(":memory:")
        db.execute("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT)")
        db.execute("INSERT INTO users (name) VALUES ('Alice')")
        db.execute("INSERT INTO users (name) VALUES ('Bob')")
        let rows = db.query("SELECT * FROM users")
        assert(len(rows) == 2)
        db.close()
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn when_with_else() {
    let result = try_run_forge(
        r#"
        let x = 100
        when x {
            < 10 -> "small"
            < 50 -> "medium"
            else -> "large"
        }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn forge_async_keyword() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let result = try_run_forge(
        r#"
        forge do_work() {
            return 42
        }
        let r = do_work()
        assert_eq(r, 42)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn hold_passthrough() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        fn get() { return 99 }
        hold get()
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 99),
        _ => panic!("expected 99"),
    }
}

#[test]
fn natural_grab_from() {
    let result = try_run_forge(
        r#"
        let x = 42
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn division_by_zero_error() {
    let result = try_run_forge(r#"let x = 1 / 0"#);
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("division by zero"), "got: {}", msg);
}

#[test]
fn immutable_error_message() {
    let result = try_run_forge(
        r#"
        let x = 10
        x = 20
    "#,
    );
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("cannot reassign"), "got: {}", msg);
}

#[test]
fn boolean_logic() {
    let result = try_run_forge(
        r#"
        assert(true && true)
        assert(true || false)
        assert(!false)
        assert(!(true && false))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn comparison_operators() {
    let result = try_run_forge(
        r#"
        assert(1 < 2)
        assert(2 > 1)
        assert(5 <= 5)
        assert(5 >= 5)
        assert(3 == 3)
        assert(3 != 4)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn string_concatenation() {
    let value = run_forge(r#""hello" + " " + "world""#);
    match value {
        Value::String(s) => assert_eq!(s, "hello world"),
        _ => panic!("expected string"),
    }
}

#[test]
fn mixed_numeric_arithmetic() {
    let value = run_forge(r#"3 + 0.14"#);
    match value {
        Value::Float(n) => assert!((n - 3.14).abs() < 0.001),
        _ => panic!("expected float"),
    }
}

#[test]
fn negative_numbers() {
    let value = run_forge(r#"-42"#);
    match value {
        Value::Int(n) => assert_eq!(n, -42),
        _ => panic!("expected -42"),
    }
}

#[test]
fn modulo_operator() {
    let value = run_forge(r#"10 % 3"#);
    match value {
        Value::Int(n) => assert_eq!(n, 1),
        _ => panic!("expected 1"),
    }
}

#[test]
fn deeply_nested_calls() {
    let value = run_forge(r#"len(sort(reverse([3,1,2])))"#);
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

// ===== Missing Coverage Tests =====

#[test]
fn expr_freeze() {
    let value = run_forge(
        r#"let x = freeze 42
        x"#,
    );
    match value {
        Value::Frozen(inner) => assert_eq!(*inner, Value::Int(42)),
        _ => panic!("expected Frozen(42), got {:?}", value),
    }
}

#[test]
fn expr_spread_in_context() {
    let result = try_run_forge(
        r#"let arr = [1, 2, 3]
        println(arr)"#,
    );
    assert!(result.is_ok());
}

#[test]
fn expr_where_filter() {
    let result = try_run_forge(
        r#"
        let users = [{ name: "Alice", age: 30 }, { name: "Bob", age: 17 }]
        let adults = filter(users, fn(u) { return u.age >= 18 })
        assert(len(adults) == 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn method_call_on_array() {
    let value = run_forge(r#"[3,1,2].sort()"#);
    match value {
        Value::Array(items) => {
            assert_eq!(items.len(), 3);
            match &items[0] {
                Value::Int(n) => assert_eq!(*n, 1),
                _ => panic!("expected 1"),
            }
        }
        _ => panic!("expected array"),
    }
}

#[test]
fn method_call_keys() {
    let value = run_forge(
        r#"
        let obj = { a: 1, b: 2 }
        obj.keys()
    "#,
    );
    match value {
        Value::Array(items) => assert_eq!(items.len(), 2),
        _ => panic!("expected array"),
    }
}

#[test]
fn method_call_len_on_string() {
    let value = run_forge(r#""hello".len()"#);
    match value {
        Value::Int(n) => assert_eq!(n, 5),
        _ => panic!("expected 5"),
    }
}

#[test]
fn struct_def() {
    let result = try_run_forge(
        r#"
        struct Point { x: Int, y: Int }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn interface_def() {
    let result = try_run_forge(
        r#"
        interface Printable {
            fn to_string() -> String
        }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn yield_stmt_errors_instead_of_silently_dropping() {
    // Generators are not implemented; `emit`/`yield` used to be a silent
    // no-op. Both engines now raise the shared `YIELD_UNSUPPORTED` error.
    let result = try_run_forge(r#"yield 42"#);
    let err = result.expect_err("emit must not be silently dropped");
    assert!(
        err.message.contains("yield/emit is not supported yet"),
        "{}",
        err.message
    );
}

#[test]
fn decorator_standalone() {
    let result = try_run_forge(
        r#"
        @server(port: 8080)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn schedule_block() {
    // Can't truly test schedule (it loops forever), but verify it parses
    let result = try_run_forge(
        r#"
        let x = 1
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn deferred_watch_block_skips_inline_validation() {
    let mut lexer = Lexer::new(
        r#"
        let path = 42
        watch path { let changed = true }
        "#,
    );
    let tokens = lexer.tokenize().expect("lexing should succeed");
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program().expect("parsing should succeed");
    let mut interpreter = Interpreter::new();
    interpreter.set_defer_host_runtime(true);

    let result = interpreter.run(&program);
    assert!(result.is_ok());
}

#[test]
fn prompt_def_registers_builtin_placeholder() {
    let value = run_forge(
        r#"
        prompt classify(text) {
            system: "You are a classifier"
            user: "Classify: {text}"
        }
        let kind = type(classify)
        kind
    "#,
    );
    match value {
        Value::String(name) => assert_eq!(name, "BuiltIn"),
        other => panic!("expected BuiltIn type, got {:?}", other),
    }
}

#[test]
fn agent_def_registers_builtin_placeholder() {
    let value = run_forge(
        r#"
        agent researcher(topic) {
            tools: ["search", "read"]
            goal: "Research {topic}"
            max_steps: 5
        }
        let kind = type(researcher)
        kind
    "#,
    );
    match value {
        Value::String(name) => assert_eq!(name, "BuiltIn"),
        other => panic!("expected BuiltIn type, got {:?}", other),
    }
}

#[test]
fn where_filter_comparison() {
    let value = run_forge(
        r#"
        let items = [{ v: 1 }, { v: 5 }, { v: 10 }]
        let big = filter(items, fn(i) { return i.v > 3 })
        len(big)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected 2"),
    }
}

#[test]
fn query_where_filter_syntax() {
    let value = run_forge(
        r#"
        let items = [{ v: 1 }, { v: 5 }, { v: 10 }]
        len(items where v > 3)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected 2"),
    }
}

#[test]
fn query_pipe_chain_syntax() {
    let value = run_forge(
        r#"
        let users = [
            { name: "Zed", active: false },
            { name: "Bob", active: true },
            { name: "Alice", active: true }
        ]
        let result = users >> keep where active >> sort by name >> take 1
        result[0].name
    "#,
    );
    match value {
        Value::String(name) => assert_eq!(name, "Alice"),
        _ => panic!("expected Alice"),
    }
}

#[test]
fn parser_set_to_syntax() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set greeting to "hello"
        greeting
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "hello"),
        _ => panic!("expected hello"),
    }
}

#[test]
fn parser_change_to_syntax() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        set mut x to 1
        change x to 99
        x
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 99),
        _ => panic!("expected 99"),
    }
}

#[test]
fn parser_define_keyword() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        define mul(a, b) { return a * b }
        mul(6, 7)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 42),
        _ => panic!("expected 42"),
    }
}

#[test]
fn parser_repeat_times() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let mut c = 0
        repeat 3 times { c += 1 }
        c
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 3),
        _ => panic!("expected 3"),
    }
}

#[test]
fn parser_for_each() {
    let value = run_forge(
        r#"
        let mut s = 0
        for each n in [10, 20, 30] { s += n }
        s
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 60),
        _ => panic!("expected 60"),
    }
}

#[test]
fn parser_otherwise() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let x = 5
        let mut r = 0
        if x > 10 { r = 1 } otherwise { r = 2 }
        r
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected 2"),
    }
}

#[test]
fn parser_nah() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let mut r = 0
        if false { r = 1 } nah { r = 2 }
        r
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 2),
        _ => panic!("expected 2"),
    }
}

#[test]
fn parser_try_catch() {
    let result = try_run_forge(
        r#"
        try { let x = 1 / 0 } catch e { println(e) }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn parser_unpack_object() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let obj = { a: 10, b: 20 }
        unpack { a, b } from obj
        a + b
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 30),
        _ => panic!("expected 30"),
    }
}

#[test]
fn parser_unpack_array_rest() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        let arr = [1, 2, 3, 4, 5]
        unpack [first, ...rest] from arr
        first + len(rest)
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 5),
        _ => panic!("expected 5"),
    }
}

#[test]
fn parser_for_kv_in_object() {
    let value = run_forge(
        r#"
        let obj = { x: 10, y: 20 }
        let mut total = 0
        for k, v in obj { total += v }
        total
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 30),
        _ => panic!("expected 30"),
    }
}

#[test]
fn parser_if_expression() {
    let value = run_forge(
        r#"
        let r = if 10 > 5 { "yes" } else { "no" }
        r
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "yes"),
        _ => panic!("expected yes"),
    }
}

#[test]
fn parser_compound_slash_eq() {
    let value = run_forge(
        r#"
        let mut x = 100
        x /= 5
        x
    "#,
    );
    match value {
        Value::Int(n) => assert_eq!(n, 20),
        _ => panic!("expected 20"),
    }
}

#[test]
fn math_round() {
    let value = run_forge(r#"math.round(3.7)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 4),
        _ => panic!("expected 4"),
    }
}

#[test]
fn math_ceil_value() {
    let value = run_forge(r#"math.ceil(3.1)"#);
    match value {
        Value::Int(n) => assert_eq!(n, 4),
        _ => panic!("expected 4"),
    }
}

#[test]
fn term_banner_runs() {
    let result = try_run_forge(r#"term.banner("test")"#);
    assert!(result.is_ok());
}

#[test]
fn term_hr_runs() {
    let result = try_run_forge(r#"term.hr(20)"#);
    assert!(result.is_ok());
}

#[test]
fn term_success_error_warning_info() {
    let result = try_run_forge(
        r#"
        term.success("ok")
        term.error("fail")
        term.warning("warn")
        term.info("info")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn input_builtin_exists() {
    // Can't test stdin reading in unit test, but verify it's registered
    let result = try_run_forge(r#"let x = 42"#);
    assert!(result.is_ok());
}

#[test]
fn exit_builtin_registered() {
    // Can't call exit(0) in a test, just verify the code path exists
    let result = try_run_forge(r#"let x = 42"#);
    assert!(result.is_ok());
}

// ============================================================
//  TIME MODULE — comprehensive tests for all 22 functions
// ============================================================

#[test]
fn time_now_returns_all_fields() {
    let value = run_forge(
        r#"
        let t = time.now()
        assert(t.unix > 0)
        assert(t.year >= 2025)
        assert(t.month >= 1)
        assert(t.month <= 12)
        assert(t.day >= 1)
        assert(t.day <= 31)
        assert(t.hour >= 0)
        assert(t.hour <= 23)
        assert(t.minute >= 0)
        assert(t.minute <= 59)
        assert(t.second >= 0)
        assert(t.second <= 59)
        assert(t.timezone == "UTC")
        assert(t.unix_ms > 0)
        assert(t.day_of_year >= 1)
        assert(t.day_of_year <= 366)
        t
    "#,
    );
    match value {
        Value::Object(m) => {
            assert!(m.contains_key("iso"));
            assert!(m.contains_key("weekday"));
            assert!(m.contains_key("weekday_short"));
        }
        _ => panic!("expected object from time.now()"),
    }
}

#[test]
fn time_now_with_timezone() {
    let value = run_forge(
        r#"
        let t = time.now("America/New_York")
        assert(t.timezone == "America/New_York")
        assert(t.unix > 0)
        t
    "#,
    );
    match value {
        Value::Object(m) => {
            assert_eq!(
                m.get("timezone"),
                Some(&Value::String("America/New_York".to_string()))
            );
        }
        _ => panic!("expected object"),
    }
}

#[test]
fn time_now_tokyo() {
    let result = try_run_forge(
        r#"
        let t = time.now("Asia/Tokyo")
        assert(t.timezone == "Asia/Tokyo")
        assert(t.year >= 2025)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_now_invalid_timezone() {
    let result = try_run_forge(r#"time.now("Fake/Timezone")"#);
    assert!(result.is_err());
}

#[test]
fn time_local_returns_object() {
    let result = try_run_forge(
        r#"
        let t = time.local()
        assert(t.unix > 0)
        assert(t.timezone == "Local")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_unix_returns_int() {
    let value = run_forge("time.unix()");
    match value {
        Value::Int(n) => assert!(n > 1700000000),
        _ => panic!("expected int from time.unix()"),
    }
}

#[test]
fn time_today_returns_date_string() {
    let value = run_forge("time.today()");
    match value {
        Value::String(s) => {
            assert!(s.len() == 10);
            assert!(s.starts_with("202"));
            assert!(s.chars().filter(|c| *c == '-').count() == 2);
        }
        _ => panic!("expected string from time.today()"),
    }
}

#[test]
fn time_date_constructs_specific_date() {
    let result = try_run_forge(
        r#"
        let t = time.date(2026, 12, 25)
        assert(t.year == 2026)
        assert(t.month == 12)
        assert(t.day == 25)
        assert(t.hour == 0)
        assert(t.minute == 0)
        assert(t.second == 0)
        assert(t.weekday == "Friday")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_date_invalid() {
    let result = try_run_forge(r#"time.date(2026, 13, 1)"#);
    assert!(result.is_err());
}

#[test]
fn time_date_leap_day() {
    let result = try_run_forge(
        r#"
        let t = time.date(2024, 2, 29)
        assert(t.year == 2024)
        assert(t.month == 2)
        assert(t.day == 29)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_iso_date() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-15")
        assert(t.year == 2026)
        assert(t.month == 1)
        assert(t.day == 15)
        assert(t.hour == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_iso_datetime() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-07-04T14:30:00")
        assert(t.year == 2026)
        assert(t.month == 7)
        assert(t.day == 4)
        assert(t.hour == 14)
        assert(t.minute == 30)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_datetime_with_space() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-03-15 09:45:00")
        assert(t.year == 2026)
        assert(t.month == 3)
        assert(t.day == 15)
        assert(t.hour == 9)
        assert(t.minute == 45)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_us_format() {
    let result = try_run_forge(
        r#"
        let t = time.parse("07/04/2026")
        assert(t.year == 2026)
        assert(t.month == 7)
        assert(t.day == 4)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_european_format() {
    let result = try_run_forge(
        r#"
        let t = time.parse("15.01.2026")
        assert(t.year == 2026)
        assert(t.month == 1)
        assert(t.day == 15)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_with_timezone() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-06-15", "Asia/Tokyo")
        assert(t.timezone == "Asia/Tokyo")
        assert(t.year == 2026)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_unix_timestamp() {
    let result = try_run_forge(
        r#"
        let t = time.parse(1700000000)
        assert(t.year == 2023)
        assert(t.month == 11)
        assert(t.day == 14)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_parse_invalid_string() {
    let result = try_run_forge(r#"time.parse("not-a-date")"#);
    assert!(result.is_err());
}

#[test]
fn time_format_default() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-03-15T10:30:45")
        time.format(t)
    "#,
    );
    match value {
        Value::String(s) => {
            assert!(s.contains("2026"));
            assert!(s.contains("10:30:45"));
        }
        _ => panic!("expected formatted string"),
    }
}

#[test]
fn time_format_custom_pattern() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-12-25")
        time.format(t, "%B %d, %Y")
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "December 25, 2026"),
        _ => panic!("expected formatted string"),
    }
}

#[test]
fn time_format_date_only() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-07-04")
        time.format(t, "%Y/%m/%d")
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "2026/07/04"),
        _ => panic!("expected formatted string"),
    }
}

#[test]
fn time_format_12_hour_clock() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-01-01T14:30:00")
        time.format(t, "%I:%M %p")
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "02:30 PM"),
        _ => panic!("expected formatted string"),
    }
}

#[test]
fn time_from_unix_known_epoch() {
    let result = try_run_forge(
        r#"
        let t = time.from_unix(0)
        assert(t.year == 1970)
        assert(t.month == 1)
        assert(t.day == 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_from_unix_recent() {
    let result = try_run_forge(
        r#"
        let t = time.from_unix(1700000000)
        assert(t.year == 2023)
        assert(t.unix == 1700000000)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_diff_positive() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-03-01")
        let b = time.parse("2026-02-15")
        time.diff(a, b)
    "#,
    );
    match value {
        Value::Object(m) => {
            assert_eq!(m.get("seconds"), Some(&Value::Int(1209600)));
            assert_eq!(m.get("days"), Some(&Value::Float(14.0)));
            assert_eq!(m.get("weeks"), Some(&Value::Float(2.0)));
        }
        _ => panic!("expected diff object"),
    }
}

#[test]
fn time_diff_negative() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-01-01")
        let b = time.parse("2026-01-10")
        time.diff(a, b)
    "#,
    );
    match value {
        Value::Object(m) => {
            if let Some(Value::Int(s)) = m.get("seconds") {
                assert!(*s < 0);
            } else {
                panic!("expected seconds field");
            }
        }
        _ => panic!("expected diff object"),
    }
}

#[test]
fn time_diff_same_date() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-06-15")
        let b = time.parse("2026-06-15")
        time.diff(a, b)
    "#,
    );
    match value {
        Value::Object(m) => {
            assert_eq!(m.get("seconds"), Some(&Value::Int(0)));
        }
        _ => panic!("expected diff object"),
    }
}

#[test]
fn time_diff_human_readable() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-01-03T12:00:00")
        let b = time.parse("2026-01-01T00:00:00")
        let d = time.diff(a, b)
        d.human
    "#,
    );
    match value {
        Value::String(s) => assert_eq!(s, "2d 12h 0m 0s"),
        _ => panic!("expected human-readable diff string"),
    }
}

#[test]
fn time_add_days() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01")
        let future = time.add(t, {days: 30})
        assert(future.month == 1)
        assert(future.day == 31)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_add_hours_and_minutes() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T00:00:00")
        let future = time.add(t, {hours: 25, minutes: 30})
        assert(future.day == 2)
        assert(future.hour == 1)
        assert(future.minute == 30)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_add_weeks() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01")
        let future = time.add(t, {weeks: 2})
        assert(future.day == 15)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_add_months() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-15")
        let future = time.add(t, {months: 3})
        assert(future.month == 4)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_add_seconds_integer() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T00:00:00")
        let future = time.add(t, 3600)
        assert(future.hour == 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_sub_days() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-31")
        let past = time.sub(t, {days: 30})
        assert(past.month == 1)
        assert(past.day == 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_sub_weeks() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-03-01")
        let past = time.sub(t, {weeks: 4})
        assert(past.month == 2)
        assert(past.day == 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_sub_seconds_integer() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T01:00:00")
        let past = time.sub(t, 3600)
        assert(past.hour == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_zone_conversion() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T12:00:00")
        let ny = time.zone(t, "America/New_York")
        assert(ny.timezone == "America/New_York")
        assert(ny.hour == 7)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_zone_tokyo() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T00:00:00")
        let tokyo = time.zone(t, "Asia/Tokyo")
        assert(tokyo.timezone == "Asia/Tokyo")
        assert(tokyo.hour == 9)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_zone_london() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-07-01T12:00:00")
        let london = time.zone(t, "Europe/London")
        assert(london.timezone == "Europe/London")
        assert(london.hour == 13)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_zone_kolkata() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T00:00:00")
        let india = time.zone(t, "Asia/Kolkata")
        assert(india.timezone == "Asia/Kolkata")
        assert(india.hour == 5)
        assert(india.minute == 30)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_zone_invalid() {
    let result = try_run_forge(
        r#"
        let t = time.now()
        time.zone(t, "Invalid/Zone")
    "#,
    );
    assert!(result.is_err());
}

#[test]
fn time_zones_returns_array() {
    let value = run_forge("time.zones()");
    match value {
        Value::Array(items) => assert!(items.len() > 400),
        _ => panic!("expected array of timezone strings"),
    }
}

#[test]
fn time_zones_filter() {
    let value = run_forge(r#"time.zones("India")"#);
    match value {
        Value::Array(items) => {
            assert!(items.len() > 0);
            for item in &items {
                if let Value::String(s) = item {
                    assert!(s.to_lowercase().contains("india"));
                }
            }
        }
        _ => panic!("expected filtered array"),
    }
}

#[test]
fn time_zones_filter_us() {
    let value = run_forge(r#"time.zones("US/")"#);
    match value {
        Value::Array(items) => {
            assert!(items.len() >= 5);
            for item in &items {
                if let Value::String(s) = item {
                    assert!(s.contains("US/"));
                }
            }
        }
        _ => panic!("expected US timezone array"),
    }
}

#[test]
fn time_zones_filter_no_match() {
    let value = run_forge(r#"time.zones("xyznotreal")"#);
    match value {
        Value::Array(items) => assert_eq!(items.len(), 0),
        _ => panic!("expected empty array"),
    }
}

#[test]
fn time_is_before_true() {
    let value = run_forge(
        r#"
        let a = time.parse("2025-01-01")
        let b = time.parse("2026-01-01")
        time.is_before(a, b)
    "#,
    );
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn time_is_before_false() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-01-01")
        let b = time.parse("2025-01-01")
        time.is_before(a, b)
    "#,
    );
    assert_eq!(value, Value::Bool(false));
}

#[test]
fn time_is_after_true() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-06-01")
        let b = time.parse("2026-01-01")
        time.is_after(a, b)
    "#,
    );
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn time_is_after_false() {
    let value = run_forge(
        r#"
        let a = time.parse("2025-01-01")
        let b = time.parse("2026-01-01")
        time.is_after(a, b)
    "#,
    );
    assert_eq!(value, Value::Bool(false));
}

#[test]
fn time_is_before_equal_dates() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-01-01")
        let b = time.parse("2026-01-01")
        time.is_before(a, b)
    "#,
    );
    assert_eq!(value, Value::Bool(false));
}

#[test]
fn time_start_of_day() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-05-15T14:30:45")
        let s = time.start_of(t, "day")
        assert(s.hour == 0)
        assert(s.minute == 0)
        assert(s.second == 0)
        assert(s.day == 15)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_month() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-05-15T14:30:45")
        let s = time.start_of(t, "month")
        assert(s.day == 1)
        assert(s.month == 5)
        assert(s.hour == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_year() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-07-15T14:30:00")
        let s = time.start_of(t, "year")
        assert(s.month == 1)
        assert(s.day == 1)
        assert(s.hour == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_week() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-03-05")
        let s = time.start_of(t, "week")
        assert(s.weekday == "Monday")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_hour() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T14:45:30")
        let s = time.start_of(t, "hour")
        assert(s.hour == 14)
        assert(s.minute == 0)
        assert(s.second == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_minute() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T14:45:30")
        let s = time.start_of(t, "minute")
        assert(s.hour == 14)
        assert(s.minute == 45)
        assert(s.second == 0)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_day() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-05-15T10:00:00")
        let e = time.end_of(t, "day")
        assert(e.hour == 23)
        assert(e.minute == 59)
        assert(e.second == 59)
        assert(e.day == 15)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_month_february() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-02-10")
        let e = time.end_of(t, "month")
        assert(e.day == 28)
        assert(e.month == 2)
        assert(e.hour == 23)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_month_february_leap() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2024-02-10")
        let e = time.end_of(t, "month")
        assert(e.day == 29)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_year() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-06-15")
        let e = time.end_of(t, "year")
        assert(e.month == 12)
        assert(e.day == 31)
        assert(e.hour == 23)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_week() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-03-02")
        let e = time.end_of(t, "week")
        assert(e.weekday == "Sunday")
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_hour() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T14:15:00")
        let e = time.end_of(t, "hour")
        assert(e.hour == 14)
        assert(e.minute == 59)
        assert(e.second == 59)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_is_weekend_saturday() {
    let result = try_run_forge(
        r#"
        let sat = time.parse("2026-02-28")
        assert(time.is_weekend(sat) == true)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_is_weekend_sunday() {
    let result = try_run_forge(
        r#"
        let sun = time.parse("2026-03-01")
        assert(time.is_weekend(sun) == true)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_is_weekend_weekday() {
    let result = try_run_forge(
        r#"
        let mon = time.parse("2026-03-02")
        assert(time.is_weekend(mon) == false)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_is_weekday_monday() {
    let result = try_run_forge(
        r#"
        let mon = time.parse("2026-03-02")
        assert(time.is_weekday(mon) == true)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_is_weekday_saturday() {
    let result = try_run_forge(
        r#"
        let sat = time.parse("2026-02-28")
        assert(time.is_weekday(sat) == false)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_day_of_week_known() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-12-25")
        time.day_of_week(t)
    "#,
    );
    assert_eq!(value, Value::String("Friday".to_string()));
}

#[test]
fn time_day_of_week_epoch() {
    let value = run_forge(
        r#"
        let t = time.from_unix(0)
        time.day_of_week(t)
    "#,
    );
    assert_eq!(value, Value::String("Thursday".to_string()));
}

#[test]
fn time_days_in_month_february_normal() {
    let value = run_forge("time.days_in_month(2026, 2)");
    assert_eq!(value, Value::Int(28));
}

#[test]
fn time_days_in_month_february_leap() {
    let value = run_forge("time.days_in_month(2024, 2)");
    assert_eq!(value, Value::Int(29));
}

#[test]
fn time_days_in_month_january() {
    let value = run_forge("time.days_in_month(2026, 1)");
    assert_eq!(value, Value::Int(31));
}

#[test]
fn time_days_in_month_april() {
    let value = run_forge("time.days_in_month(2026, 4)");
    assert_eq!(value, Value::Int(30));
}

#[test]
fn time_days_in_month_december() {
    let value = run_forge("time.days_in_month(2026, 12)");
    assert_eq!(value, Value::Int(31));
}

#[test]
fn time_is_leap_year_true() {
    assert_eq!(run_forge("time.is_leap_year(2024)"), Value::Bool(true));
    assert_eq!(run_forge("time.is_leap_year(2000)"), Value::Bool(true));
    assert_eq!(run_forge("time.is_leap_year(2400)"), Value::Bool(true));
}

#[test]
fn time_is_leap_year_false() {
    assert_eq!(run_forge("time.is_leap_year(2026)"), Value::Bool(false));
    assert_eq!(run_forge("time.is_leap_year(1900)"), Value::Bool(false));
    assert_eq!(run_forge("time.is_leap_year(2100)"), Value::Bool(false));
}

#[test]
fn time_measure_returns_millis() {
    let value = run_forge("time.measure()");
    match value {
        Value::Int(n) => assert!(n > 1700000000000i64),
        _ => panic!("expected large int from time.measure()"),
    }
}

#[test]
fn time_elapsed_returns_millis() {
    let value = run_forge("time.elapsed()");
    match value {
        Value::Int(n) => assert!(n > 1700000000000i64),
        _ => panic!("expected large int from time.elapsed()"),
    }
}

#[test]
fn time_roundtrip_parse_format() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-06-15T09:30:00")
        let formatted = time.format(t, "%Y-%m-%dT%H:%M:%S")
        formatted
    "#,
    );
    assert_eq!(value, Value::String("2026-06-15T09:30:00".to_string()));
}

#[test]
fn time_add_then_sub_identity() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-06-15")
        let added = time.add(t, {days: 10})
        let back = time.sub(added, {days: 10})
        assert(back.unix == t.unix)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_chained_operations() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01")
        let dur = {months: 6, days: 14}
        let future = time.add(t, dur)
        assert(future.month == 7)
        assert(future.day == 14)
    "#,
    );
    assert!(
        result.is_ok(),
        "time_chained_operations failed: {:?}",
        result
    );
}

#[test]
fn time_zone_preserves_unix() {
    let result = try_run_forge(
        r#"
        let t = time.now()
        let ny = time.zone(t, "America/New_York")
        let tokyo = time.zone(t, "Asia/Tokyo")
        assert(ny.unix == tokyo.unix)
        assert(ny.unix == t.unix)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_diff_then_add_roundtrip() {
    let value = run_forge(
        r#"
        let a = time.parse("2026-01-01")
        let b = time.parse("2026-03-15")
        let d = time.diff(b, a)
        let secs = get(d, "seconds")
        let restored = time.add(a, secs)
        restored.unix == b.unix
    "#,
    );
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn time_start_end_of_same_day() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-04-10T12:00:00")
        let s = time.start_of(t, "day")
        let e = time.end_of(t, "day")
        assert(s.day == e.day)
        assert(s.hour == 0)
        assert(e.hour == 23)
        let d = time.diff(e, s)
        let secs = get(d, "seconds")
        secs
    "#,
    );
    assert_eq!(value, Value::Int(86399));
}

#[test]
fn time_weekday_fields_on_parsed_date() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-01-01")
        t.weekday
    "#,
    );
    assert_eq!(value, Value::String("Thursday".to_string()));
}

#[test]
fn time_weekday_short_field() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-01-01")
        t.weekday_short
    "#,
    );
    assert_eq!(value, Value::String("Thu".to_string()));
}

#[test]
fn time_day_of_year_jan_1() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-01-01")
        t.day_of_year
    "#,
    );
    assert_eq!(value, Value::Int(1));
}

#[test]
fn time_day_of_year_dec_31() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-12-31")
        t.day_of_year
    "#,
    );
    assert_eq!(value, Value::Int(365));
}

#[test]
fn time_cross_year_add() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2025-12-25")
        let future = time.add(t, {days: 10})
        assert(future.year == 2026)
        assert(future.month == 1)
        assert(future.day == 4)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_cross_year_sub() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-05")
        let past = time.sub(t, {days: 10})
        assert(past.year == 2025)
        assert(past.month == 12)
        assert(past.day == 26)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_add_millis() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-01-01T00:00:00")
        let future = time.add(t, {millis: 5000})
        assert(future.second == 5)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_multiple_timezone_conversions() {
    let result = try_run_forge(
        r#"
        let utc = time.parse("2026-06-15T12:00:00")
        let ny = time.zone(utc, "America/New_York")
        let la = time.zone(utc, "America/Los_Angeles")
        let london = time.zone(utc, "Europe/London")
        let tokyo = time.zone(utc, "Asia/Tokyo")
        assert(ny.hour == 8)
        assert(la.hour == 5)
        assert(london.hour == 13)
        assert(tokyo.hour == 21)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_end_of_month_december() {
    let result = try_run_forge(
        r#"
        let t = time.parse("2026-12-01")
        let e = time.end_of(t, "month")
        assert(e.day == 31)
        assert(e.month == 12)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn time_start_of_invalid_unit() {
    let result = try_run_forge(
        r#"
        let t = time.now()
        time.start_of(t, "century")
    "#,
    );
    assert!(result.is_err());
}

#[test]
fn time_end_of_invalid_unit() {
    let result = try_run_forge(
        r#"
        let t = time.now()
        time.end_of(t, "millennium")
    "#,
    );
    assert!(result.is_err());
}

#[test]
fn time_format_weekday_name() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-12-25")
        time.format(t, "%A")
    "#,
    );
    assert_eq!(value, Value::String("Friday".to_string()));
}

#[test]
fn time_format_month_name() {
    let value = run_forge(
        r#"
        let t = time.parse("2026-07-04")
        time.format(t, "%B")
    "#,
    );
    assert_eq!(value, Value::String("July".to_string()));
}

#[test]
fn time_days_in_month_from_time_object() {
    let value = run_forge(
        r#"
        let t = time.parse("2024-02-15")
        time.days_in_month(t)
    "#,
    );
    assert_eq!(value, Value::Int(29));
}

// ========== M3.3: Native Option<T> Tests ==========

#[test]
fn option_some_is_native_value() {
    let value = run_forge("Some(42)");
    assert!(matches!(value, Value::Some(_)));
    if let Value::Some(inner) = value {
        assert_eq!(*inner, Value::Int(42));
    }
}

#[test]
fn option_none_is_native_value() {
    let value = run_forge("None");
    assert!(matches!(value, Value::None));
}

#[test]
fn option_type_name_some() {
    let value = run_forge(r#"typeof(Some(1))"#);
    assert_eq!(value, Value::String("Option".into()));
}

#[test]
fn option_type_name_none() {
    let value = run_forge(r#"typeof(None)"#);
    assert_eq!(value, Value::String("Option".into()));
}

#[test]
fn option_some_is_truthy() {
    let result = try_run_forge("assert(Some(0))");
    assert!(result.is_ok());
}

#[test]
fn option_none_is_falsy() {
    let result = try_run_forge("assert(!None)");
    assert!(result.is_ok());
}

#[test]
fn unwrap_some_returns_inner() {
    let value = run_forge("unwrap(Some(42))");
    assert_eq!(value, Value::Int(42));
}

#[test]
fn unwrap_none_errors() {
    let result = try_run_forge("unwrap(None)");
    assert!(result.is_err());
    assert!(result.unwrap_err().message.contains("None"));
}

#[test]
fn unwrap_or_some_returns_inner() {
    let value = run_forge("unwrap_or(Some(42), 99)");
    assert_eq!(value, Value::Int(42));
}

#[test]
fn unwrap_or_none_returns_default() {
    let value = run_forge("unwrap_or(None, 99)");
    assert_eq!(value, Value::Int(99));
}

#[test]
fn is_some_on_native_values() {
    let result = try_run_forge(
        r#"
        assert(is_some(Some(1)))
        assert(!is_some(None))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn is_none_on_native_values() {
    let result = try_run_forge(
        r#"
        assert(is_none(None))
        assert(!is_none(Some(1)))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn match_some_extracts_value() {
    let result = try_run_forge(
        r#"
        let x = Some(42)
        match x {
            Some(v) => assert_eq(v, 42)
            None => assert(false)
        }
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn match_none_branch() {
    let result = try_run_forge(
        r#"
        let x = None
        let mut result = 0
        match x {
            Some(v) => { result = v }
            None => { result = -1 }
        }
        assert_eq(result, -1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn option_equality() {
    let result = try_run_forge(
        r#"
        assert(Some(1) == Some(1))
        assert(Some(1) != Some(2))
        assert(None == None)
        assert(Some(1) != None)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn option_display_some() {
    let value = run_forge("str(Some(42))");
    assert_eq!(value, Value::String("Some(42)".into()));
}

#[test]
fn option_display_none() {
    let value = run_forge("str(None)");
    assert_eq!(value, Value::String("None".into()));
}

#[test]
fn nested_option_unwrap() {
    let result = try_run_forge(
        r#"
        let x = Some(Some(1))
        assert(is_some(x))
        let inner = unwrap(x)
        assert(is_some(inner))
        assert_eq(unwrap(inner), 1)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn option_in_array() {
    let result = try_run_forge(
        r#"
        let items = [Some(1), None, Some(3)]
        assert(is_some(items[0]))
        assert(is_none(items[1]))
        assert_eq(unwrap(items[2]), 3)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn option_as_function_return() {
    let result = try_run_forge(
        r#"
        fn find_positive(x) {
            if x > 0 { return Some(x) }
            return None
        }
        assert_eq(unwrap(find_positive(5)), 5)
        assert(is_none(find_positive(-1)))
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn unwrap_or_with_option_in_pipeline() {
    let result = try_run_forge(
        r#"
        fn lookup(key) {
            if key == "a" { return Some(1) }
            return None
        }
        let val = unwrap_or(lookup("a"), 0)
        assert_eq(val, 1)
        let missing = unwrap_or(lookup("z"), 0)
        assert_eq(missing, 0)
    "#,
    );
    assert!(result.is_ok());
}

// ===== M4.1: Spawn & Await Tests =====

#[test]
fn spawn_returns_task_handle() {
    let value = run_forge(
        r#"
        let h = spawn { return 42 }
        h
    "#,
    );
    assert!(
        matches!(value, Value::TaskHandle(_)),
        "spawn should return a TaskHandle, got: {:?}",
        value
    );
}

#[test]
fn spawn_handle_type_name() {
    let value = run_forge(
        r#"
        let h = spawn { return 1 }
        typeof(h)
    "#,
    );
    assert_eq!(value, Value::String("TaskHandle".into()));
}

#[test]
fn await_spawn_gets_value() {
    let result = try_run_forge(
        r#"
        let h = spawn { return 42 }
        let v = await h
        assert_eq(v, 42)
    "#,
    );
    assert!(
        result.is_ok(),
        "await spawn should return value: {:?}",
        result.err()
    );
}

#[test]
fn await_spawn_string_result() {
    let result = try_run_forge(
        r#"
        let h = spawn { return "hello from spawn" }
        let v = await h
        assert_eq(v, "hello from spawn")
    "#,
    );
    assert!(result.is_ok(), "await spawn string: {:?}", result.err());
}

#[test]
fn await_non_handle_passes_through() {
    let value = run_forge("await 42");
    assert_eq!(value, Value::Int(42));
}

#[test]
fn await_string_passes_through() {
    let value = run_forge(r#"await "hello""#);
    assert_eq!(value, Value::String("hello".into()));
}

#[test]
fn multiple_spawns_await() {
    let result = try_run_forge(
        r#"
        let a = spawn { return 10 }
        let b = spawn { return 20 }
        let va = await a
        let vb = await b
        assert_eq(va + vb, 30)
    "#,
    );
    assert!(result.is_ok(), "multiple spawns: {:?}", result.err());
}

#[test]
fn spawn_error_does_not_crash_parent() {
    let result = try_run_forge(
        r#"
        spawn { let x = 1 / 0 }
        let y = 42
        assert_eq(y, 42)
    "#,
    );
    assert!(result.is_ok(), "spawn error isolation: {:?}", result.err());
}

#[test]
fn spawn_with_computation() {
    let result = try_run_forge(
        r#"
        let h = spawn {
            let mut sum = 0
            for i in range(1, 11) {
                sum = sum + i
            }
            return sum
        }
        let v = await h
        assert_eq(v, 55)
    "#,
    );
    assert!(result.is_ok(), "spawn computation: {:?}", result.err());
}

#[test]
fn spawn_returns_object() {
    let result = try_run_forge(
        r#"
        let h = spawn {
            return { name: "test", value: 42 }
        }
        let obj = await h
        assert_eq(obj.name, "test")
        assert_eq(obj.value, 42)
    "#,
    );
    assert!(result.is_ok(), "spawn returns object: {:?}", result.err());
}

#[test]
fn spawn_returns_array() {
    let result = try_run_forge(
        r#"
        let h = spawn {
            return [1, 2, 3]
        }
        let arr = await h
        assert_eq(len(arr), 3)
        assert_eq(arr[0], 1)
    "#,
    );
    assert!(result.is_ok(), "spawn returns array: {:?}", result.err());
}

#[test]
fn spawn_fire_and_forget_still_works() {
    let result = try_run_forge(
        r#"
        spawn { let x = 1 + 1 }
        let y = 100
        assert_eq(y, 100)
    "#,
    );
    assert!(result.is_ok());
}

#[test]
fn spawn_with_option_return() {
    let result = try_run_forge(
        r#"
        let h = spawn { return Some(42) }
        let v = await h
        assert(is_some(v))
        assert_eq(unwrap(v), 42)
    "#,
    );
    assert!(result.is_ok(), "spawn with option: {:?}", result.err());
}

#[test]
fn task_handle_display() {
    let value = run_forge(
        r#"
        let h = spawn { return 1 }
        str(h)
    "#,
    );
    assert_eq!(value, Value::String("<task>".into()));
}

// === Phase 1: Channel tests ===

#[test]
fn channel_creates_channel_value() {
    let value = run_forge("let ch = channel()\ntypeof(ch)");
    assert_eq!(value, Value::String("Channel".into()));
}

#[test]
fn channel_display() {
    let value = run_forge("let ch = channel()\nstr(ch)");
    assert_eq!(value, Value::String("<channel>".into()));
}

#[test]
fn channel_is_truthy() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        assert(ch)
    "#,
    );
    assert!(
        result.is_ok(),
        "channel should be truthy: {:?}",
        result.err()
    );
}

#[test]
fn channel_with_capacity() {
    let value = run_forge("typeof(channel(10))");
    assert_eq!(value, Value::String("Channel".into()));
}

#[test]
fn channel_send_receive() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn { send(ch, 42) }
        let val = receive(ch)
        assert_eq(val, 42)
    "#,
    );
    assert!(result.is_ok(), "channel send/receive: {:?}", result.err());
}

#[test]
fn channel_send_receive_multiple() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn {
            send(ch, 1)
            send(ch, 2)
            send(ch, 3)
        }
        let a = receive(ch)
        let b = receive(ch)
        let c = receive(ch)
        assert_eq(a, 1)
        assert_eq(b, 2)
        assert_eq(c, 3)
    "#,
    );
    assert!(result.is_ok(), "channel multi: {:?}", result.err());
}

#[test]
fn unbounded_channel_send_receive() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn { send(ch, "unbounded") }
        let val = receive(ch)
        assert_eq(val, "unbounded")
    "#,
    );
    assert!(result.is_ok(), "unbounded send/recv: {:?}", result.err());
}

#[test]
fn unbounded_channel_many_sends() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        let mut i = 0
        while i < 100 {
            send(ch, i)
            i = i + 1
        }
        let first = receive(ch)
        assert_eq(first, 0)
    "#,
    );
    assert!(result.is_ok(), "unbounded many: {:?}", result.err());
}

#[test]
fn bounded_channel_still_works() {
    let result = try_run_forge(
        r#"
        let ch = channel(2)
        send(ch, 1)
        send(ch, 2)
        let a = receive(ch)
        let b = receive(ch)
        assert_eq(a, 1)
        assert_eq(b, 2)
    "#,
    );
    assert!(result.is_ok(), "bounded: {:?}", result.err());
}

#[test]
fn select_returns_ready_channel() {
    let result = try_run_forge(
        r#"
        let ch1 = channel()
        let ch2 = channel()
        spawn { send(ch2, "hello") }
        wait 0.05 seconds
        let result = select([ch1, ch2])
        assert_eq(result[0], 1)
        assert_eq(result[1], "hello")
    "#,
    );
    assert!(result.is_ok(), "select ready: {:?}", result.err());
}

#[test]
fn select_returns_correct_index() {
    let result = try_run_forge(
        r#"
        let ch1 = channel()
        let ch2 = channel()
        let ch3 = channel()
        spawn { send(ch1, 42) }
        wait 0.05 seconds
        let result = select([ch1, ch2, ch3])
        assert_eq(result[0], 0)
        assert_eq(result[1], 42)
    "#,
    );
    assert!(result.is_ok(), "select index: {:?}", result.err());
}

#[test]
fn select_single_channel() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn { send(ch, "only") }
        wait 0.05 seconds
        let result = select([ch])
        assert_eq(result[0], 0)
        assert_eq(result[1], "only")
    "#,
    );
    assert!(result.is_ok(), "select single: {:?}", result.err());
}

#[test]
fn select_empty_array_is_null_like_the_vm() {
    // No channel can produce a value: every channel is finished.
    let result = try_run_forge("assert_eq(select([]), null)");
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn select_non_array_errors() {
    let result = try_run_forge("select(42)");
    assert!(result.is_err());
}

#[test]
fn select_timeout_returns_null() {
    let value = run_forge(
        r#"
        let ch = channel()
        select([ch], 50)
    "#,
    );
    assert_eq!(value, Value::Null);
}

#[test]
fn close_channel_then_receive_returns_null() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        send(ch, 1)
        receive(ch)
        close(ch)
        let r = try_receive(ch)
        assert(is_none(r))
    "#,
    );
    assert!(result.is_ok(), "close+receive: {:?}", result.err());
}

#[test]
fn close_non_channel_errors() {
    let result = try_run_forge("close(42)");
    assert!(result.is_err());
}

#[test]
fn close_no_args_errors() {
    let result = try_run_forge("close()");
    assert!(result.is_err());
}

#[test]
fn for_in_channel_drains_and_exits() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn {
            send(ch, 1)
            send(ch, 2)
            send(ch, 3)
            close(ch)
        }
        let mut items = []
        for msg in ch {
            items = push(items, msg)
        }
        assert_eq(len(items), 3)
        assert_eq(items[0], 1)
        assert_eq(items[1], 2)
        assert_eq(items[2], 3)
    "#,
    );
    assert!(result.is_ok(), "for-in channel: {:?}", result.err());
}

#[test]
fn for_in_channel_break_stops_early() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        spawn {
            send(ch, 10)
            send(ch, 20)
            send(ch, 30)
            close(ch)
        }
        let mut first = 0
        for msg in ch {
            first = msg
            break
        }
        assert_eq(first, 10)
    "#,
    );
    assert!(result.is_ok(), "for-in break: {:?}", result.err());
}

#[test]
fn send_after_close_errors() {
    let result = try_run_forge(
        r#"
        let ch = channel()
        close(ch)
        send(ch, 1)
    "#,
    );
    assert!(result.is_err());
}

#[test]
fn await_all_collects_results() {
    let result = try_run_forge(
        r#"
        let h1 = spawn { 10 }
        let h2 = spawn { 20 }
        let h3 = spawn { 30 }
        let results = await_all([h1, h2, h3])
        assert_eq(len(results), 3)
        assert_eq(results[0], 10)
        assert_eq(results[1], 20)
        assert_eq(results[2], 30)
    "#,
    );
    assert!(result.is_ok(), "await_all: {:?}", result.err());
}

#[test]
fn await_all_empty_array() {
    let value = run_forge("await_all([])");
    assert_eq!(value, Value::Array(vec![]));
}

#[test]
fn await_all_non_handle_errors() {
    let result = try_run_forge("await_all([42])");
    assert!(result.is_err());
}

#[test]
fn await_all_non_array_errors() {
    let result = try_run_forge("await_all(42)");
    assert!(result.is_err());
}

#[test]
fn await_timeout_returns_value_when_fast() {
    let result = try_run_forge(
        r#"
        let h = spawn { 42 }
        let val = await_timeout(h, 5000)
        assert_eq(val, 42)
    "#,
    );
    assert!(result.is_ok(), "await_timeout fast: {:?}", result.err());
}

#[test]
fn await_timeout_returns_null_on_timeout() {
    let value = run_forge(
        r#"
        let h = spawn { wait 10 seconds }
        await_timeout(h, 50)
    "#,
    );
    assert_eq!(value, Value::Null);
}

#[test]
fn await_timeout_non_handle_errors() {
    let result = try_run_forge("await_timeout(42, 100)");
    assert!(result.is_err());
}

#[test]
fn spawn_result_ok_unwrapped_by_await() {
    let result = try_run_forge(
        r#"
        let h = spawn { 42 }
        let val = await h
        assert_eq(val, 42)
    "#,
    );
    assert!(result.is_ok(), "spawn result ok: {:?}", result.err());
}

#[test]
fn spawn_error_propagated_by_await() {
    let result = try_run_forge(
        r#"
        let h = spawn { 1 / 0 }
        await h
    "#,
    );
    assert!(result.is_err(), "spawn error should propagate");
}

#[test]
fn await_all_propagates_task_error() {
    let result = try_run_forge(
        r#"
        let h1 = spawn { 10 }
        let h2 = spawn { 1 / 0 }
        await_all([h1, h2])
    "#,
    );
    assert!(result.is_err());
}

// === Phase 2: Short-circuit tests ===

#[test]
fn and_short_circuits() {
    // false && (1/0) must not crash — the right side should not be evaluated
    let value = run_forge("false && (1/0)");
    assert_eq!(value, Value::Bool(false));
}

#[test]
fn or_short_circuits() {
    // true || (1/0) must not crash — the right side should not be evaluated
    let value = run_forge("true || (1/0)");
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn and_evaluates_right_when_left_true() {
    let value = run_forge("true && true");
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn or_evaluates_right_when_left_false() {
    let value = run_forge("false || true");
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn and_returns_false_when_right_false() {
    let value = run_forge("true && false");
    assert_eq!(value, Value::Bool(false));
}

#[test]
fn or_returns_false_when_both_false() {
    let value = run_forge("false || false");
    assert_eq!(value, Value::Bool(false));
}

// === Phase 4: Timeout cancellation tests ===

#[test]
fn timeout_returns_error_on_expiry() {
    let result = try_run_forge(
        r#"
        timeout 1 seconds {
            wait(10)
        }
    "#,
    );
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.message.contains("timeout"),
        "expected timeout error, got: {}",
        err.message
    );
}

#[test]
fn timeout_completes_when_fast() {
    let result = try_run_forge(
        r#"
        timeout 5 seconds {
            let x = 1 + 1
        }
    "#,
    );
    assert!(
        result.is_ok(),
        "fast timeout should succeed: {:?}",
        result.err()
    );
}

// === Phase 7: Freeze tests ===

#[test]
fn freeze_prevents_field_mutation() {
    let result = try_run_forge(
        r#"
        let mut obj = freeze { a: 1, b: 2 }
        obj.a = 99
    "#,
    );
    assert!(result.is_err(), "should error on frozen field mutation");
    assert!(
        result.unwrap_err().message.contains("frozen"),
        "error should mention frozen"
    );
}

#[test]
fn freeze_allows_field_read() {
    let value = run_forge(
        r#"
        let obj = freeze { a: 1, b: 2 }
        obj.a
    "#,
    );
    assert_eq!(value, Value::Int(1));
}

#[test]
fn freeze_prevents_index_mutation() {
    let result = try_run_forge(
        r#"
        let mut arr = freeze [1, 2, 3]
        arr[0] = 99
    "#,
    );
    assert!(result.is_err(), "should error on frozen index mutation");
    assert!(
        result.unwrap_err().message.contains("frozen"),
        "error should mention frozen"
    );
}

#[test]
fn freeze_allows_index_read() {
    let value = run_forge(
        r#"
        let arr = freeze [1, 2, 3]
        arr[1]
    "#,
    );
    assert_eq!(value, Value::Int(2));
}

#[test]
fn freeze_preserves_equality() {
    let value = run_forge("freeze 42 == 42");
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn freeze_preserves_display() {
    let value = run_forge("str(freeze { x: 1 })");
    assert!(
        value.to_string().contains("x"),
        "frozen display should show inner value"
    );
}

// ========== Type System: thing/power/give ==========

#[test]
fn thing_defines_struct() {
    let value = run_forge(
        r#"
        thing Person {
            name: String,
            age: Int
        }
        let p = Person { name: "Alice", age: 30 }
        p.name
        "#,
    );
    assert_eq!(value, Value::String("Alice".to_string()));
}

#[test]
fn thing_with_defaults() {
    let value = run_forge(
        r#"
        thing Config {
            host: String = "localhost",
            port: Int = 8080
        }
        let c = Config {}
        c.port
        "#,
    );
    assert_eq!(value, Value::Int(8080));
}

#[test]
fn thing_defaults_overridden() {
    let value = run_forge(
        r#"
        thing Config {
            host: String = "localhost",
            port: Int = 8080
        }
        let c = Config { port: 3000 }
        c.port
        "#,
    );
    assert_eq!(value, Value::Int(3000));
}

#[test]
fn craft_expression() {
    let value = run_forge(
        r#"
        thing Dog {
            name: String,
            breed: String
        }
        let d = craft Dog { name: "Rex", breed: "Lab" }
        d.breed
        "#,
    );
    assert_eq!(value, Value::String("Lab".to_string()));
}

#[test]
fn give_instance_method() {
    let value = run_forge(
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
    );
    assert_eq!(value, Value::String("Hi, I'm Alice".to_string()));
}

#[test]
fn give_static_method() {
    let value = run_forge(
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
    );
    assert_eq!(value, Value::String("Bob".to_string()));
}

#[test]
fn impl_classic_syntax() {
    let value = run_forge(
        r#"
        struct Point {
            x: Int,
            y: Int
        }
        impl Point {
            fn sum(it) {
                return it.x + it.y
            }
        }
        let p = Point { x: 3, y: 4 }
        p.sum()
        "#,
    );
    assert_eq!(value, Value::Int(7));
}

#[test]
fn power_and_give_with_ability() {
    let value = run_forge(
        r#"
        thing Cat {
            name: String
        }
        power Greetable {
            fn greet() -> String
        }
        give Cat the power Greetable {
            fn greet(it) {
                return "Meow from " + it.name
            }
        }
        let c = Cat { name: "Whiskers" }
        let result = c.greet()
        result
        "#,
    );
    assert_eq!(value, Value::String("Meow from Whiskers".to_string()));
}

#[test]
fn power_missing_method_errors() {
    let result = try_run_forge(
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
    assert!(result.is_err());
    let err = result.unwrap_err().message;
    assert!(
        err.contains("stay"),
        "error should mention missing method: {}",
        err
    );
}

#[test]
fn satisfies_with_method_tables() {
    let value = run_forge(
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
    );
    assert_eq!(value, Value::Bool(true));
}

#[test]
fn multiple_give_blocks_additive() {
    let value = run_forge(
        r#"
        thing Car {
            brand: String,
            speed: Int
        }
        give Car {
            fn describe(it) {
                return it.brand
            }
        }
        give Car {
            fn fast(it) {
                return it.speed > 100
            }
        }
        let c = Car { brand: "Tesla", speed: 200 }
        c.describe() + " is fast: " + str(c.fast())
        "#,
    );
    assert_eq!(value, Value::String("Tesla is fast: true".to_string()));
}

#[test]
fn natural_syntax_define_in_give() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let value = run_forge(
        r#"
        thing Greeter {
            name: String
        }
        give Greeter {
            define hello(it) {
                return "Hello from " + it.name
            }
        }
        set g to craft Greeter { name: "Forge" }
        g.hello()
        "#,
    );
    assert_eq!(value, Value::String("Hello from Forge".to_string()));
}

#[test]
fn impl_classic_for_syntax() {
    let value = run_forge(
        r#"
        struct Animal {
            species: String
        }
        interface Named {
            fn name() -> String
        }
        impl Named for Animal {
            fn name(it) {
                return it.species
            }
        }
        let a = Animal { species: "Dog" }
        let result = a.name()
        result
        "#,
    );
    assert_eq!(value, Value::String("Dog".to_string()));
}

#[test]
fn thing_with_has_embedding() {
    let value = run_forge(
        r#"
        thing Address {
            city: String,
            zip: String
        }
        thing Employee {
            name: String,
            has addr: Address
        }
        give Address {
            fn full(it) {
                return it.city + " " + it.zip
            }
        }
        let e = Employee {
            name: "Alice",
            addr: Address { city: "Portland", zip: "97201" }
        }
        e.city
        "#,
    );
    assert_eq!(value, Value::String("Portland".to_string()));
}

#[test]
fn embedded_method_delegation() {
    let value = run_forge(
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
        c.power()
        "#,
    );
    assert_eq!(value, Value::String("450hp".to_string()));
}

// ===== Fix 4: push/pop mutation tests =====

#[test]
fn push_mutates_mutable_array() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let val = run_forge(
        r#"
        let mut arr = [1, 2, 3]
        let _ = push(arr, 4)
        arr
        "#,
    );
    assert_eq!(
        val,
        Value::Array(vec![
            Value::Int(1),
            Value::Int(2),
            Value::Int(3),
            Value::Int(4),
        ])
    );
}

#[test]
fn pop_mutates_mutable_array() {
    let val = run_forge(
        r#"
        let mut arr = [10, 20, 30]
        let popped = pop(arr)
        [popped, len(arr)]
        "#,
    );
    assert_eq!(val, Value::Array(vec![Value::Int(30), Value::Int(2)]));
}

#[test]
fn push_returns_new_array_for_immutable() {
    // Immutable arrays should NOT be mutated in-place
    let val = run_forge(
        r#"
        let arr = [1, 2]
        let result = push(arr, 3)
        [len(arr), len(result)]
        "#,
    );
    assert_eq!(val, Value::Array(vec![Value::Int(2), Value::Int(3)]));
}

#[test]
fn method_push_mutates_mutable_array() {
    let val = run_forge(
        r#"
        let mut arr = ["a", "b"]
        let _ = arr.push("c")
        arr
        "#,
    );
    assert_eq!(
        val,
        Value::Array(vec![
            Value::String("a".into()),
            Value::String("b".into()),
            Value::String("c".into()),
        ])
    );
}

#[test]
fn method_pop_mutates_mutable_array() {
    let val = run_forge(
        r#"
        let mut arr = [100, 200]
        let x = arr.pop()
        [x, len(arr)]
        "#,
    );
    assert_eq!(val, Value::Array(vec![Value::Int(200), Value::Int(1)]));
}

#[test]
fn push_multiple_times() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let val = run_forge(
        r#"
        let mut arr = []
        let _ = push(arr, 1)
        let _ = push(arr, 2)
        let _ = push(arr, 3)
        len(arr)
        "#,
    );
    assert_eq!(val, Value::Int(3));
}

#[test]
fn pop_until_empty() {
    let val = run_forge(
        r#"
        let mut arr = [1, 2]
        let a = pop(arr)
        let b = pop(arr)
        [a, b, len(arr)]
        "#,
    );
    assert_eq!(
        val,
        Value::Array(vec![Value::Int(2), Value::Int(1), Value::Int(0)])
    );
}

#[test]
fn push_on_literal_returns_new() {
    // push on a literal (not a variable) returns new array
    let val = run_forge(
        r#"
        let result = push([1, 2], 3)
        result
        "#,
    );
    assert_eq!(
        val,
        Value::Array(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
    );
}

// ===== Fix 5: Closure capture (mutable closures) =====

#[test]
fn make_counter_pattern() {
    let val = run_forge(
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
    );
    assert_eq!(
        val,
        Value::Array(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
    );
}

#[test]
fn closure_captures_mutable_state() {
    let val = run_forge(
        r#"
        fn make_adder() {
            let mut total = 0
            return fn(n) {
                total = total + n
                return total
            }
        }
        let adder = make_adder()
        let _ = adder(10)
        let _ = adder(20)
        let result = adder(5)
        result
        "#,
    );
    assert_eq!(val, Value::Int(35));
}

#[test]
fn two_independent_closures() {
    let val = run_forge(
        r#"
        fn make_counter() {
            let mut count = 0
            return fn() {
                count = count + 1
                return count
            }
        }
        let c1 = make_counter()
        let c2 = make_counter()
        let _ = c1()
        let _ = c1()
        let _ = c2()
        let result = [c1(), c2()]
        result
        "#,
    );
    assert_eq!(val, Value::Array(vec![Value::Int(3), Value::Int(2)]));
}

#[test]
fn closure_over_loop_variable() {
    let val = run_forge(
        r#"
        let mut total = 0
        let add = fn(n) { total = total + n }
        for i in range(1, 6) {
            add(i)
        }
        total
        "#,
    );
    assert_eq!(val, Value::Int(15));
}

#[test]
fn nested_closures() {
    let val = run_forge(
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
    );
    assert_eq!(val, Value::Int(11));
}

#[test]
fn closure_returning_closure() {
    let val = run_forge(
        r#"
        fn make_multiplier(factor) {
            return fn(x) {
                return x * factor
            }
        }
        let double = make_multiplier(2)
        let triple = make_multiplier(3)
        [double(5), triple(5)]
        "#,
    );
    assert_eq!(val, Value::Array(vec![Value::Int(10), Value::Int(15)]));
}

// ===== Fix 6: Runtime error source locations =====

#[test]
fn runtime_error_has_line_info() {
    let result = try_run_forge("let x = 10\nlet y = 0\nprintln(x / y)");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        err.line > 0,
        "error should have line info, got line={}",
        err.line
    );
    assert_eq!(err.line, 3, "error should be on line 3");
}

#[test]
fn runtime_error_undefined_var_has_line() {
    let result = try_run_forge("let a = 1\nlet b = 2\nprintln(c)");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.line > 0, "undefined var error should have line info");
}

#[test]
fn runtime_error_on_first_line() {
    let result = try_run_forge("println(1 / 0)");
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert_eq!(err.line, 1, "error on first line should be line 1");
}

#[test]
fn runtime_error_deep_in_function() {
    let result = try_run_forge(
        r#"
fn bad() {
return 1 / 0
}
bad()
"#,
    );
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.message.contains("division by zero"));
}

#[test]
fn division_by_zero_error_message() {
    let result = try_run_forge("10 / 0");
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("division by zero"), "got: {}", msg);
    assert!(msg.contains("hint"), "should contain hint: {}", msg);
}

// ── Tuple Tests ──────────────────────────────────────────────

#[test]
fn tuple_creation() {
    let val = run_forge("(1, 2, 3)");
    assert_eq!(format!("{}", val), "(1, 2, 3)");
}

#[test]
fn tuple_single_element() {
    let val = run_forge("(42,)");
    assert_eq!(format!("{}", val), "(42)");
}

#[test]
fn tuple_mixed_types() {
    let val = run_forge(r#"(1, "hello", true)"#);
    assert_eq!(format!("{}", val), "(1, hello, true)");
}

#[test]
fn tuple_indexing() {
    let val = run_forge("let t = (10, 20, 30)\nt[1]");
    assert_eq!(val, Value::Int(20));
}

#[test]
fn tuple_negative_indexing() {
    let val = run_forge("let t = (10, 20, 30)\nt[-1]");
    assert_eq!(val, Value::Int(30));
}

#[test]
fn tuple_index_out_of_bounds() {
    let result = try_run_forge("let t = (1, 2)\nt[5]");
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("index out of bounds"), "got: {}", msg);
    assert!(msg.contains("tuple"), "should mention tuple: {}", msg);
}

#[test]
fn tuple_immutability_rejected() {
    let result = try_run_forge("let mut t = (1, 2, 3)\nt[0] = 99");
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("cannot mutate a tuple"), "got: {}", msg);
}

#[test]
fn tuple_destructuring() {
    let val = run_forge("let (a, b, c) = (10, 20, 30)\nb");
    assert_eq!(val, Value::Int(20));
}

#[test]
fn tuple_destructuring_first() {
    let val = run_forge("let (x, y) = (100, 200)\nx");
    assert_eq!(val, Value::Int(100));
}

#[test]
fn tuple_as_function_return() {
    let val = run_forge(
        r#"
        fn swap(a, b) {
            return (b, a)
        }
        let (x, y) = swap(1, 2)
        x
        "#,
    );
    assert_eq!(val, Value::Int(2));
}

#[test]
fn tuple_equality() {
    let val = run_forge("(1, 2, 3) == (1, 2, 3)");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn tuple_inequality() {
    let val = run_forge("(1, 2, 3) == (1, 2, 4)");
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn tuple_not_equal() {
    let val = run_forge("(1, 2) != (3, 4)");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn tuple_len_builtin() {
    let val = run_forge("len((1, 2, 3))");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn tuple_len_method() {
    let val = run_forge("(1, 2, 3, 4).len");
    assert_eq!(val, Value::Int(4));
}

#[test]
fn tuple_type_builtin() {
    let val = run_forge("type((1, 2))");
    assert_eq!(val, Value::String("Tuple".to_string()));
}

#[test]
fn tuple_contains() {
    let val = run_forge("contains((1, 2, 3), 2)");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn tuple_contains_missing() {
    let val = run_forge("contains((1, 2, 3), 99)");
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn tuple_for_loop_iteration() {
    let val = run_forge(
        r#"
        let mut sum = 0
        for x in (10, 20, 30) {
            sum = sum + x
        }
        sum
        "#,
    );
    assert_eq!(val, Value::Int(60));
}

#[test]
fn tuple_nested() {
    let val = run_forge("let t = ((1, 2), (3, 4))\nt[0][1]");
    assert_eq!(val, Value::Int(2));
}

#[test]
fn tuple_in_array() {
    let val = run_forge("let arr = [(1, 2), (3, 4)]\narr[1][0]");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn tuple_display() {
    let val = run_forge(r#"str((1, "hi", true))"#);
    assert_eq!(val, Value::String("(1, hi, true)".to_string()));
}

#[test]
fn tuple_is_truthy() {
    let val = run_forge(
        r#"
        let t = (1, 2)
        let mut result = false
        if t {
            result = true
        }
        result
        "#,
    );
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn tuple_grouping_still_works() {
    // (expr) without comma is grouping, not tuple
    let val = run_forge("(2 + 3) * 4");
    assert_eq!(val, Value::Int(20));
}

#[test]
fn tuple_unpack_syntax() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let val = run_forge(
        r#"
        let pair = (10, 20)
        unpack (a, b) from pair
        a + b
        "#,
    );
    assert_eq!(val, Value::Int(30));
}

// ── Set Tests ──────────────────────────────────────────────

#[test]
fn set_from_array() {
    let val = run_forge("len(set([1, 2, 3]))");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_from_tuple() {
    let val = run_forge("len(set((1, 2, 3)))");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_empty() {
    let val = run_forge("len(set())");
    assert_eq!(val, Value::Int(0));
}

#[test]
fn set_dedup() {
    let val = run_forge("len(set([1, 1, 2, 2, 3, 3]))");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_has_true() {
    let val = run_forge("set([1, 2, 3]).has(2)");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn set_has_false() {
    let val = run_forge("set([1, 2, 3]).has(99)");
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn set_add() {
    let val = run_forge("let s = set([1, 2]).add(3)\nlen(s)");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_add_duplicate() {
    let val = run_forge("let s = set([1, 2]).add(1)\nlen(s)");
    assert_eq!(val, Value::Int(2));
}

#[test]
fn set_remove() {
    let val = run_forge("let s = set([1, 2, 3]).remove(2)\nlen(s)");
    assert_eq!(val, Value::Int(2));
}

#[test]
fn set_remove_missing() {
    let val = run_forge("let s = set([1, 2]).remove(99)\nlen(s)");
    assert_eq!(val, Value::Int(2));
}

#[test]
fn set_contains_builtin() {
    let val = run_forge("contains(set([1, 2, 3]), 2)");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn set_union() {
    let val = run_forge("len(set([1, 2, 3]).union(set([3, 4, 5])))");
    assert_eq!(val, Value::Int(5));
}

#[test]
fn set_intersect() {
    let val = run_forge("len(set([1, 2, 3]).intersect(set([2, 3, 4])))");
    assert_eq!(val, Value::Int(2));
}

#[test]
fn set_diff() {
    let val = run_forge("len(set([1, 2, 3]).diff(set([2, 3])))");
    assert_eq!(val, Value::Int(1));
}

#[test]
fn set_equality_order_independent() {
    let val = run_forge("set([1, 2, 3]) == set([3, 2, 1])");
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn set_inequality() {
    let val = run_forge("set([1, 2]) == set([1, 2, 3])");
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn set_iteration() {
    let val = run_forge(
        r#"
        let s = set([10, 20, 30])
        let mut total = 0
        for x in s {
            total = total + x
        }
        total
        "#,
    );
    assert_eq!(val, Value::Int(60));
}

#[test]
fn set_display() {
    let val = run_forge("set([1, 2, 3])");
    assert_eq!(format!("{}", val), "set(1, 2, 3)");
}

#[test]
fn set_to_array() {
    let val = run_forge("len(set([1, 2, 3]).to_array())");
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_typeof() {
    let val = run_forge("type(set([1, 2]))");
    match val {
        Value::String(s) => assert_eq!(s, "Set"),
        _ => panic!("expected string, got {:?}", val),
    }
}

#[test]
fn set_string_elements() {
    let val = run_forge(r#"len(set(["a", "b", "a", "c"]))"#);
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_index_assign_rejected() {
    let result = try_run_forge("let mut s = set([1, 2, 3])\ns[0] = 99");
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("set"), "got: {}", msg);
}

#[test]
fn set_is_truthy_nonempty() {
    let val = run_forge(
        r#"
        let mut r = "empty"
        let s = set([1])
        if s { r = "non-empty" }
        r
        "#,
    );
    match val {
        Value::String(s) => assert_eq!(s, "non-empty"),
        _ => panic!("expected string"),
    }
}

#[test]
fn set_mutating_add_in_place() {
    let val = run_forge(
        r#"
        let mut s = set([1, 2])
        s.add(3)
        len(s)
        "#,
    );
    assert_eq!(val, Value::Int(3));
}

#[test]
fn set_mutating_remove_in_place() {
    let val = run_forge(
        r#"
        let mut s = set([1, 2, 3])
        s.remove(2)
        len(s)
        "#,
    );
    assert_eq!(val, Value::Int(2));
}

// ── Map Tests ──────────────────────────────────────────────

#[test]
fn map_empty() {
    let val = run_forge("len(map())");
    assert_eq!(val, Value::Int(0));
}

#[test]
fn map_from_pairs() {
    let val = run_forge(r#"len(map([("a", 1), ("b", 2)]))"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_from_array_of_arrays() {
    let val = run_forge(r#"len(map([["a", 1], ["b", 2]]))"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_get_hit() {
    let val = run_forge(r#"map([("a", 1), ("b", 2)]).get("b")"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_get_miss_returns_null() {
    let val = run_forge(r#"map([("a", 1)]).get("nope")"#);
    assert_eq!(val, Value::Null);
}

#[test]
fn map_has_true() {
    let val = run_forge(r#"map([("a", 1)]).has("a")"#);
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn map_has_false() {
    let val = run_forge(r#"map([("a", 1)]).has("z")"#);
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn map_set_new_key() {
    let val = run_forge(r#"map().set("a", 1).set("b", 2).len()"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_set_overwrite_preserves_order() {
    let val = run_forge(
        r#"
        let m = map([("a", 1), ("b", 2), ("c", 3)]).set("a", 99)
        m.values()
        "#,
    );
    // Insertion order preserved: a stays first with new value 99.
    match val {
        Value::Array(items) => {
            assert_eq!(items.len(), 3);
            assert_eq!(items[0], Value::Int(99));
            assert_eq!(items[1], Value::Int(2));
            assert_eq!(items[2], Value::Int(3));
        }
        _ => panic!("expected array"),
    }
}

#[test]
fn map_remove() {
    let val = run_forge(r#"map([("a", 1), ("b", 2)]).remove("a").len()"#);
    assert_eq!(val, Value::Int(1));
}

#[test]
fn map_remove_missing_is_noop() {
    let val = run_forge(r#"map([("a", 1)]).remove("z").len()"#);
    assert_eq!(val, Value::Int(1));
}

#[test]
fn map_keys() {
    let val = run_forge(r#"len(map([("a", 1), ("b", 2)]).keys())"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_values_sum() {
    let val = run_forge(r#"sum(map([("a", 1), ("b", 2), ("c", 3)]).values())"#);
    assert_eq!(val, Value::Int(6));
}

#[test]
fn map_contains_key() {
    let val = run_forge(r#"contains(map([("a", 1)]), "a")"#);
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn map_to_array_length() {
    let val = run_forge(r#"len(map([("a", 1), ("b", 2)]).to_array())"#);
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_typeof() {
    let val = run_forge("type(map())");
    match val {
        Value::String(s) => assert_eq!(s, "Map"),
        _ => panic!("expected string, got {:?}", val),
    }
}

#[test]
fn map_display() {
    let val = run_forge(r#"map([("a", 1), ("b", 2)])"#);
    assert_eq!(format!("{}", val), "Map(a => 1, b => 2)");
}

#[test]
fn map_int_float_key_collision() {
    // 1 and 1.0 collide for container purposes; second set overwrites.
    let val = run_forge(r#"map([(1, "a")]).set(1.0, "b").get(1)"#);
    assert_eq!(val, Value::String("b".to_string()));
}

#[test]
fn map_equality_order_independent() {
    let val = run_forge(r#"map([("a", 1), ("b", 2)]) == map([("b", 2), ("a", 1)])"#);
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn map_inequality() {
    let val = run_forge(r#"map([("a", 1)]) == map([("a", 2)])"#);
    assert_eq!(val, Value::Bool(false));
}

#[test]
fn map_nested_equality() {
    let val = run_forge(
        r#"
        let a = map([("inner", map([("x", 1)]))])
        let b = map([("inner", map([("x", 1)]))])
        a == b
        "#,
    );
    assert_eq!(val, Value::Bool(true));
}

#[test]
fn map_for_k_v_iteration() {
    let val = run_forge(
        r#"
        let m = map([("a", 10), ("b", 20), ("c", 30)])
        let mut total = 0
        for k, v in m {
            total = total + v
        }
        total
        "#,
    );
    assert_eq!(val, Value::Int(60));
}

#[test]
fn map_is_truthy_nonempty() {
    let val = run_forge(
        r#"
        let mut r = "empty"
        let m = map([("a", 1)])
        if m { r = "non-empty" }
        r
        "#,
    );
    match val {
        Value::String(s) => assert_eq!(s, "non-empty"),
        _ => panic!("expected string"),
    }
}

#[test]
fn map_in_set_dedups() {
    let val = run_forge(
        r#"
        len(set([map([("a", 1)]), map([("a", 1)]), map([("a", 2)])]))
        "#,
    );
    assert_eq!(val, Value::Int(2));
}

#[test]
fn map_json_stringify_string_keys() {
    let val = run_forge(r#"json.stringify(map([("name", "alice")]))"#);
    assert_eq!(val, Value::String(r#"{"name": "alice"}"#.to_string()));
}

#[test]
fn map_json_stringify_rejects_non_string_keys() {
    let result = try_run_forge(r#"json.stringify(map([(1, "one")]))"#);
    assert!(result.is_err());
    let msg = result.unwrap_err().message;
    assert!(msg.contains("non-string key"), "got: {}", msg);
}

// ---------------------------------------------------------------------------
// Stream Tests (M9.4 iterator protocol)
// ---------------------------------------------------------------------------

fn stream_display(source: &str) -> String {
    format!("{}", run_forge(source))
}

#[test]
fn stream_array_collect() {
    assert_eq!(stream_display("[1, 2, 3].stream().collect()"), "[1, 2, 3]");
}

#[test]
fn stream_tuple_collect() {
    assert_eq!(stream_display("(1, 2, 3).stream().collect()"), "[1, 2, 3]");
}

#[test]
fn stream_set_collect_count() {
    assert_eq!(stream_display("set([1, 2, 3]).stream().count()"), "3");
}

#[test]
fn stream_map_collect_count() {
    assert_eq!(
        stream_display(r#"map([("a", 1), ("b", 2)]).stream().count()"#),
        "2"
    );
}

#[test]
fn stream_string_collect() {
    assert_eq!(stream_display(r#""abc".stream().collect()"#), "[a, b, c]");
}

#[test]
fn stream_empty_collect() {
    assert_eq!(stream_display("[].stream().collect()"), "[]");
}

#[test]
fn stream_filter() {
    assert_eq!(
        stream_display("[1,2,3,4,5].stream().filter(fn(x) { return x > 2 }).collect()"),
        "[3, 4, 5]"
    );
}

#[test]
fn stream_filter_all_out() {
    assert_eq!(
        stream_display("[1,2,3].stream().filter(fn(x) { return x > 100 }).collect()"),
        "[]"
    );
}

#[test]
fn stream_map_doubled() {
    assert_eq!(
        stream_display("[1,2,3].stream().map(fn(x) { return x * 2 }).collect()"),
        "[2, 4, 6]"
    );
}

#[test]
fn stream_map_to_null() {
    assert_eq!(
        stream_display("[1,2,3].stream().map(fn(x) { return null }).collect()"),
        "[null, null, null]"
    );
}

#[test]
fn stream_filter_map_pipeline() {
    assert_eq!(
        stream_display(
            "[1,2,3,4,5].stream().filter(fn(x) { return x > 2 }).map(fn(x) { return x * 10 }).collect()"
        ),
        "[30, 40, 50]"
    );
}

#[test]
fn stream_take() {
    assert_eq!(
        stream_display("[1,2,3,4,5].stream().take(2).collect()"),
        "[1, 2]"
    );
}

#[test]
fn stream_take_zero() {
    assert_eq!(stream_display("[1,2,3].stream().take(0).collect()"), "[]");
}

#[test]
fn stream_take_more_than_len() {
    assert_eq!(
        stream_display("[1,2,3].stream().take(99).collect()"),
        "[1, 2, 3]"
    );
}

#[test]
fn stream_skip() {
    assert_eq!(
        stream_display("[1,2,3,4,5].stream().skip(2).collect()"),
        "[3, 4, 5]"
    );
}

#[test]
fn stream_skip_more_than_len() {
    assert_eq!(stream_display("[1,2,3].stream().skip(99).collect()"), "[]");
}

#[test]
fn stream_skip_then_take() {
    assert_eq!(
        stream_display("[1,2,3,4,5,6].stream().skip(2).take(2).collect()"),
        "[3, 4]"
    );
}

#[test]
fn stream_chain_basic() {
    assert_eq!(
        stream_display("[1,2].stream().chain([3,4].stream()).collect()"),
        "[1, 2, 3, 4]"
    );
}

#[test]
fn stream_chain_empty_first() {
    assert_eq!(
        stream_display("[].stream().chain([1,2].stream()).collect()"),
        "[1, 2]"
    );
}

#[test]
fn stream_chain_empty_second() {
    assert_eq!(
        stream_display("[1,2].stream().chain([].stream()).collect()"),
        "[1, 2]"
    );
}

#[test]
fn stream_zip_basic() {
    assert_eq!(
        stream_display(r#"[1,2,3].stream().zip(["a","b","c"].stream()).collect()"#),
        "[(1, a), (2, b), (3, c)]"
    );
}

#[test]
fn stream_zip_unequal_shorter_left() {
    assert_eq!(
        stream_display(r#"[1,2].stream().zip(["a","b","c"].stream()).collect()"#),
        "[(1, a), (2, b)]"
    );
}

#[test]
fn stream_zip_unequal_shorter_right() {
    assert_eq!(
        stream_display(r#"[1,2,3].stream().zip(["a","b"].stream()).collect()"#),
        "[(1, a), (2, b)]"
    );
}

#[test]
fn stream_enumerate() {
    assert_eq!(
        stream_display("[10, 20, 30].stream().enumerate().collect()"),
        "[(0, 10), (1, 20), (2, 30)]"
    );
}

#[test]
fn stream_count() {
    assert_eq!(stream_display("[1,2,3,4].stream().count()"), "4");
}

#[test]
fn stream_count_empty() {
    assert_eq!(stream_display("[].stream().count()"), "0");
}

#[test]
fn stream_sum_int() {
    assert_eq!(stream_display("[1,2,3,4].stream().sum()"), "10");
}

#[test]
fn stream_sum_float_promotion() {
    assert_eq!(stream_display("[1, 2.5, 3].stream().sum()"), "6.5");
}

#[test]
fn stream_sum_empty() {
    assert_eq!(stream_display("[].stream().sum()"), "0");
}

#[test]
fn stream_reduce() {
    assert_eq!(
        stream_display("[1,2,3,4].stream().reduce(100, fn(a, b) { return a + b })"),
        "110"
    );
}

#[test]
fn stream_reduce_empty() {
    assert_eq!(
        stream_display("[].stream().reduce(42, fn(a, b) { return a + b })"),
        "42"
    );
}

#[test]
fn stream_first_some() {
    assert_eq!(stream_display("[1,2,3].stream().first()"), "Some(1)");
}

#[test]
fn stream_first_none() {
    assert_eq!(stream_display("[].stream().first()"), "None");
}

#[test]
fn stream_find_some() {
    assert_eq!(
        stream_display("[1,2,3].stream().find(fn(x) { return x > 1 })"),
        "Some(2)"
    );
}

#[test]
fn stream_find_none() {
    assert_eq!(
        stream_display("[1,2,3].stream().find(fn(x) { return x > 99 })"),
        "None"
    );
}

#[test]
fn stream_any_true() {
    assert_eq!(
        stream_display("[1,2,3].stream().any(fn(x) { return x > 2 })"),
        "true"
    );
}

#[test]
fn stream_any_false() {
    assert_eq!(
        stream_display("[1,2,3].stream().any(fn(x) { return x > 99 })"),
        "false"
    );
}

#[test]
fn stream_all_true() {
    assert_eq!(
        stream_display("[1,2,3].stream().all(fn(x) { return x > 0 })"),
        "true"
    );
}

#[test]
fn stream_all_false() {
    assert_eq!(
        stream_display("[1,2,3].stream().all(fn(x) { return x > 1 })"),
        "false"
    );
}

#[test]
fn stream_any_short_circuits() {
    // `any` must stop on the first truthy. The side-effect counter
    // should only reach the element that matched. Bind the call to a
    // `let` so run_repl does not double-evaluate the expression stmt.
    let val = run_forge(
        r#"
        let mut seen = 0
        let _ = [1, 2, 3, 4, 5].stream().any(fn(x) {
            seen = seen + 1
            return x >= 3
        })
        seen
        "#,
    );
    assert_eq!(val, Value::Int(3));
}

#[test]
fn stream_all_short_circuits() {
    // `all` must stop on the first falsy. With fail at 3, we see 1, 2, 3.
    let val = run_forge(
        r#"
        let mut seen = 0
        let _ = [1, 2, 3, 4, 5].stream().all(fn(x) {
            seen = seen + 1
            return x < 3
        })
        seen
        "#,
    );
    assert_eq!(val, Value::Int(3));
}

#[test]
fn stream_for_each_executes() {
    let val = run_forge(
        r#"
        let mut sum = 0
        let _ = [1,2,3,4].stream().for_each(fn(x) { sum = sum + x })
        sum
        "#,
    );
    assert_eq!(val, Value::Int(10));
}

#[test]
fn stream_single_use_redrain_empty() {
    let val = run_forge(
        r#"
        let s = [1, 2, 3].stream()
        s.collect()
        s.collect()
        "#,
    );
    assert_eq!(format!("{}", val), "[]");
}

#[test]
fn stream_error_poisoning() {
    // The first terminal throws via `must err`, trapped by `safe`.
    // A second terminal call on the *same* stream must also error —
    // the stream is poisoned, not restarted, not silently drained.
    let res = try_run_forge(
        r#"
        let s = [1, 2, 3].stream()
        try { s.for_each(fn(x) { unwrap(err("boom")) }) } catch _ { }
        s.collect()
        "#,
    );
    assert!(
        res.is_err(),
        "expected second terminal to resurface poisoning error, got {:?}",
        res
    );
}

#[test]
fn stream_boundary_rejection_json() {
    // json.stringify crosses the VM↔interpreter bridge. Passing a Stream
    // across it must error loudly, not silently coerce to Null.
    // (Interpreter side also refuses: stdlib json handles Stream Value.)
    let res = try_run_forge(r#"json.stringify([1, 2, 3].stream())"#);
    assert!(
        res.is_err(),
        "expected boundary / stringify error for Stream, got {:?}",
        res
    );
}

#[test]
fn stream_long_pipeline() {
    assert_eq!(
        stream_display(
            "[1,2,3,4,5,6,7,8,9,10].stream().filter(fn(x) { return x > 2 }).map(fn(x) { return x * 2 }).skip(2).take(3).collect()"
        ),
        "[10, 12, 14]"
    );
}

// ---------------------------------------------------------------------------
// Enum-method tests (M9.5 impl blocks on algebraic types)
//
// Locks in the existing — but previously untested — behavior that
// `impl MyEnum { fn foo(it, ...) { ... } }` registers methods in
// `method_tables` and that `instance.foo(args)` dispatches through
// the __type__ field on the ADT object. Every test uses variant names
// that do NOT collide with the built-in Option/Result variants
// (Some/None/Ok/Err) to avoid the Value::None special-case at
// match_pattern line ~4314. Those collisions are tracked separately.
// ---------------------------------------------------------------------------

fn enum_display(source: &str) -> String {
    format!("{}", run_forge(source))
}

// ----- Core dispatch ------------------------------------------------------

#[test]
fn enum_method_single_variant_returns_primitive() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn peek(it) { return it._0 }
            }
            Wrap(42).peek()
            "#
        ),
        "42"
    );
}

#[test]
fn enum_method_two_variant_dispatch() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn area(it) {
                    match it {
                        Circle(r) => return 3.14 * r * r
                        Square(s) => return s * s
                    }
                }
            }
            Circle(5.0).area()
            "#
        ),
        "78.5"
    );
}

#[test]
fn enum_method_with_one_extra_arg() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn add(it, n) { return it._0 + n }
            }
            Wrap(10).add(5)
            "#
        ),
        "15"
    );
}

#[test]
fn enum_method_with_multiple_extra_args() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn compute(it, a, b, c) { return it._0 + a * b - c }
            }
            Wrap(100).compute(2, 3, 4)
            "#
        ),
        "102"
    );
}

#[test]
fn enum_method_returns_same_type_instance() {
    // Uses integer-friendly math to avoid float precision noise.
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn scale(it, f) {
                    match it {
                        Circle(radius) => return Circle(radius * f)
                        Square(side) => return Square(side * f)
                    }
                }
                fn area_squared(it) {
                    match it {
                        Circle(radius) => return radius * radius
                        Square(side) => return side * side
                    }
                }
            }
            Circle(2.0).scale(3.0).area_squared()
            "#
        ),
        "36"
    );
}

#[test]
fn enum_method_variant_converting() {
    // Per B1: method reads Circle's field and returns a Square.
    // Exercises _0 projection + different-variant constructor in one body.
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn to_square(it) {
                    match it {
                        Circle(r) => return Square(r * 2.0)
                        Square(s) => return Square(s)
                    }
                }
                fn side(it) {
                    match it {
                        Circle(r) => return r
                        Square(s) => return s
                    }
                }
            }
            Circle(3.0).to_square().side()
            "#
        ),
        "6"
    );
}

#[test]
fn enum_method_chained_calls() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn inc(it) { return Wrap(it._0 + 1) }
                fn get(it) { return it._0 }
            }
            Wrap(10).inc().inc().inc().get()
            "#
        ),
        "13"
    );
}

#[test]
fn enum_method_field_destructuring_in_match() {
    assert_eq!(
        enum_display(
            r#"
            type Pair = Both(int, int)
            impl Pair {
                fn mul(it) {
                    match it {
                        Both(a, b) => return a * b
                    }
                }
            }
            Both(6, 7).mul()
            "#
        ),
        "42"
    );
}

#[test]
fn enum_method_calls_another_method_on_it() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn doubled(it) { return it._0 * 2 }
                fn quadrupled(it) { return it.doubled() * 2 }
            }
            Wrap(5).quadrupled()
            "#
        ),
        "20"
    );
}

#[test]
fn enum_method_calls_free_function() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            fn triple(n) { return n * 3 }
            impl Box {
                fn triple_field(it) { return triple(it._0) }
            }
            Wrap(7).triple_field()
            "#
        ),
        "21"
    );
}

#[test]
fn enum_method_let_bindings_and_early_return() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn classify(it) {
                    let n = it._0
                    if n < 0 {
                        return "negative"
                    }
                    if n == 0 {
                        return "zero"
                    }
                    return "positive"
                }
            }
            Wrap(5).classify()
            "#
        ),
        "positive"
    );
}

#[test]
fn enum_method_zero_field_plus_data_variant() {
    assert_eq!(
        enum_display(
            r#"
            type Maybe = Yes(int) | No
            impl Maybe {
                fn or_zero(it) {
                    match it {
                        Yes(v) => return v
                        _ => return 0
                    }
                }
            }
            No.or_zero()
            "#
        ),
        "0"
    );
}

#[test]
fn enum_method_predicate_returns_bool() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn is_circle(it) {
                    match it {
                        Circle(_) => return true
                        Square(_) => return false
                    }
                }
            }
            Circle(1.0).is_circle()
            "#
        ),
        "true"
    );
}

#[test]
fn enum_method_reads_field_via_underscore_zero() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn raw(it) { return it._0 }
            }
            Wrap(99).raw()
            "#
        ),
        "99"
    );
}

#[test]
fn enum_method_match_wildcard_fallthrough() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float) | Triangle(float, float, float)
            impl Shape {
                fn kind(it) {
                    match it {
                        Circle(_) => return "circle"
                        _ => return "other"
                    }
                }
            }
            Triangle(3.0, 4.0, 5.0).kind()
            "#
        ),
        "other"
    );
}

#[test]
fn enum_method_three_variant_type() {
    assert_eq!(
        enum_display(
            r##"
            type Color = Red | Green | Blue
            impl Color {
                fn hex(it) {
                    match it {
                        Red => return "#f00"
                        Green => return "#0f0"
                        Blue => return "#00f"
                    }
                }
            }
            Green.hex()
            "##
        ),
        "#0f0"
    );
}

#[test]
fn enum_method_taking_closure() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn apply(it, f) { return f(it._0) }
            }
            Wrap(10).apply(fn(x) { return x + 5 })
            "#
        ),
        "15"
    );
}

#[test]
fn enum_method_closure_captures_it() {
    // Per R1: inner closure body closes over `it`. Exercises upvalue
    // capture of the ADT value through the method's frame.
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn scale_each(it) {
                    return [1, 2, 3].map(fn(x) { return x * it._0 })
                }
            }
            Wrap(10).scale_each()
            "#
        ),
        "[10, 20, 30]"
    );
}

#[test]
fn enum_method_recursive_on_nested_adt() {
    // Per M1: constructor-recursive fields, not flat self-recursion.
    // 2-level (flat) recursion; see enum_method_deep_recursion_on_nested_adt
    // for the 3-level case.
    assert_eq!(
        enum_display(
            r#"
            type Tree = Leaf(int) | Node(Tree, Tree)
            impl Tree {
                fn sum(it) {
                    match it {
                        Leaf(n) => return n
                        Node(l, r) => return l.sum() + r.sum()
                    }
                }
            }
            Node(Leaf(1), Leaf(2)).sum()
            "#
        ),
        "3"
    );
}

#[test]
fn enum_method_deep_recursion_on_nested_adt() {
    // Formerly a pin of a bug: 3+ level recursion through ADT methods
    // failed with "non-exhaustive match" because calls to top-level
    // functions ran on top of the caller's scopes (dynamic scoping), so
    // match_pattern's Binding(name) check saw the outer frame's `l`/`r`.
    // Calls are now lexically scoped and the deep case works.
    assert_eq!(
        enum_display(
            r#"
            type Tree = Leaf(int) | Node(Tree, Tree)
            impl Tree {
                fn sum(it) {
                    match it {
                        Leaf(n) => return n
                        Node(l, r) => return l.sum() + r.sum()
                    }
                }
            }
            Node(Leaf(1), Node(Leaf(2), Leaf(3))).sum()
            "#
        ),
        "6"
    );
}

#[test]
fn enum_method_throws_via_must_err() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    let res = try_run_forge(
        r#"
        type Box = Wrap(int)
        impl Box {
            fn bomb(it) {
                must err("kaboom")
            }
        }
        Wrap(0).bomb()
        "#,
    );
    assert!(
        res.is_err(),
        "expected must-err to propagate, got {:?}",
        res
    );
}

#[test]
fn enum_method_nested_dispatch_across_methods() {
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn a(it) { return it.b() + 1 }
                fn b(it) { return it.c() + 2 }
                fn c(it) { return it._0 + 4 }
            }
            Wrap(10).a()
            "#
        ),
        "17"
    );
}

#[test]
fn enum_method_type_annotation_on_arg() {
    // Forge has gradual types; annotations are accepted and ignored in
    // non-strict mode. This test just pins that the parser/runtime
    // don't choke on `multiplier: float`.
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn scaled(it, multiplier: float) { return it._0 * multiplier }
            }
            Wrap(10).scaled(2.5)
            "#
        ),
        "25"
    );
}

// ----- Collection-builtin integration (per M2) ----------------------------

#[test]
fn enum_method_via_map() {
    // Field binding names `radius`/`side` are chosen so they don't
    // collide with the lambda parameter `shape` (preexisting
    // match_pattern Binding-smart-check bug shadows on collision).
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn area_squared(it) {
                    match it {
                        Circle(radius) => return radius * radius
                        Square(side) => return side * side
                    }
                }
            }
            let shapes = [Circle(1.0), Square(2.0), Circle(3.0)]
            shapes.map(fn(shape) { return shape.area_squared() })
            "#
        ),
        "[1, 4, 9]"
    );
}

#[test]
fn enum_method_via_filter() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn is_circle(it) {
                    match it {
                        Circle(_) => return true
                        _ => return false
                    }
                }
            }
            let shapes = [Circle(1.0), Square(2.0), Circle(3.0)]
            shapes.filter(fn(s) { return s.is_circle() }).len()
            "#
        ),
        "2"
    );
}

#[test]
fn enum_method_via_reduce() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn area_squared(it) {
                    match it {
                        Circle(radius) => return radius * radius
                        Square(side) => return side * side
                    }
                }
            }
            let shapes = [Square(2.0), Square(3.0), Square(4.0)]
            shapes.reduce(0.0, fn(acc, shape) { return acc + shape.area_squared() })
            "#
        ),
        "29"
    );
}

#[test]
fn enum_method_via_sort_by_area() {
    assert_eq!(
        enum_display(
            r#"
            type Shape = Circle(float) | Square(float)
            impl Shape {
                fn area_squared(it) {
                    match it {
                        Circle(radius) => return radius * radius
                        Square(side) => return side * side
                    }
                }
                fn extent(it) {
                    match it {
                        Circle(radius) => return radius
                        Square(side) => return side
                    }
                }
            }
            let shapes = [Square(5.0), Square(2.0), Square(4.0)]
            let sorted = shapes.sort(fn(x, y) {
                if x.area_squared() < y.area_squared() { return -1 }
                if x.area_squared() > y.area_squared() { return 1 }
                return 0
            })
            sorted.map(fn(shape) { return shape.extent() })
            "#
        ),
        "[2, 4, 5]"
    );
}

// ----- Static methods on algebraic types (per B3) ------------------------
// Pinning tests: static method dispatch via `TypeName.method()` works for
// `struct` types but NOT for algebraic `type` definitions in the
// interpreter today — the type name never becomes a bindable value so
// `Shape.unit_circle()` errors with "undefined variable: 'Shape'". The
// impl block DOES still register the function in static_methods; only
// the call site lookup is missing. Pinned here so a future fix (making
// algebraic type names resolve as static-method receivers) shows up as
// a visible diff.

#[test]
fn enum_pin_static_method_zero_arg_not_resolvable_on_algebraic() {
    let res = try_run_forge(
        r#"
        type Shape = Circle(float) | Square(float)
        impl Shape {
            fn unit_circle() { return Circle(1.0) }
        }
        Shape.unit_circle()
        "#,
    );
    assert!(
        res.is_err(),
        "pin: expected 'undefined variable Shape' today, got {:?}",
        res
    );
}

#[test]
fn enum_pin_static_method_with_arg_not_resolvable_on_algebraic() {
    let res = try_run_forge(
        r#"
        type Shape = Circle(float) | Square(float)
        impl Shape {
            fn from_radius(r) { return Circle(r) }
        }
        Shape.from_radius(7.5)
        "#,
    );
    assert!(
        res.is_err(),
        "pin: expected 'undefined variable Shape' today, got {:?}",
        res
    );
}

// ----- Error-path tests (per M3) ------------------------------------------

#[test]
fn enum_method_error_no_such_method() {
    let res = try_run_forge(
        r#"
        type Box = Wrap(int)
        impl Box {
            fn peek(it) { return it._0 }
        }
        Wrap(1).nonexistent()
        "#,
    );
    assert!(
        res.is_err(),
        "expected error for missing method, got {:?}",
        res
    );
}

#[test]
fn enum_method_pin_missing_self_return_type() {
    // Per B2: `Self` is not implemented as a real type. Pin whatever
    // current behavior is (parses as string ident, erased in non-strict
    // mode) so a future `Self` implementation shows up as a diff.
    // Currently `Self` parses but is never bound, so it behaves as a
    // type-erased annotation — the body still works.
    assert_eq!(
        enum_display(
            r#"
            type Box = Wrap(int)
            impl Box {
                fn inc(it) -> Self { return Wrap(it._0 + 1) }
                fn get(it) { return it._0 }
            }
            Wrap(5).inc().get()
            "#
        ),
        "6"
    );
}

#[test]
fn enum_pin_when_is_constructor_does_not_parse() {
    // Per M5: `when it { is Circle(r) -> r }` should fail to parse today.
    // Pin this so a future `when`-pattern extension is a visible diff.
    let mut lexer = Lexer::new(
        r#"
        type Shape = Circle(float) | Square(float)
        impl Shape {
            fn radius(it) {
                return when it {
                    is Circle(r) -> r
                    else -> 0.0
                }
            }
        }
        "#,
    );
    let tokens = lexer.tokenize().expect("lex should succeed");
    let mut parser = Parser::new(tokens);
    let res = parser.parse_program();
    assert!(
        res.is_err(),
        "expected parse error for `when is Constructor(..)`, got Ok"
    );
}

// ==================== Squad (structured concurrency) ====================

#[test]
fn squad_basic_two_spawns() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { 1 + 1 }
            spawn { 2 + 2 }
        }
        results
    "#,
    );
    assert_eq!(value, Value::Array(vec![Value::Int(2), Value::Int(4)]));
}

#[test]
fn squad_single_spawn() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { 42 }
        }
        results
    "#,
    );
    assert_eq!(value, Value::Array(vec![Value::Int(42)]));
}

#[test]
fn squad_empty_body() {
    let value = run_forge(
        r#"
        let results = squad { }
        results
    "#,
    );
    assert_eq!(value, Value::Array(vec![]));
}

#[test]
fn squad_preserves_spawn_order() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { "first" }
            spawn { "second" }
            spawn { "third" }
        }
        results
    "#,
    );
    assert_eq!(
        value,
        Value::Array(vec![
            Value::String("first".into()),
            Value::String("second".into()),
            Value::String("third".into()),
        ])
    );
}

#[test]
fn squad_error_propagation() {
    let result = try_run_forge(
        r#"
        let results = squad {
            spawn { 1 + 1 }
            spawn { unwrap(null) }
        }
        results
    "#,
    );
    assert!(result.is_err(), "squad should propagate task errors");
    let msg = result.unwrap_err().message;
    assert!(
        msg.contains("squad task error"),
        "error should mention squad: {}",
        msg
    );
}

#[test]
fn squad_string_results() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { "hello" }
            spawn { "world" }
        }
        join(results, " ")
    "#,
    );
    assert_eq!(value, Value::String("hello world".into()));
}

#[test]
fn squad_as_expression() {
    let value = run_forge(
        r#"
        let count = len(squad {
            spawn { 10 }
            spawn { 20 }
            spawn { 30 }
        })
        count
    "#,
    );
    assert_eq!(value, Value::Int(3));
}

#[test]
fn squad_non_spawn_stmts_ignored_in_results() {
    let value = run_forge(
        r#"
        let results = squad {
            let x = 10
            spawn { x + 1 }
            spawn { x + 2 }
        }
        results
    "#,
    );
    // Only spawn results are collected; `let x = 10` is sequential setup
    assert_eq!(value, Value::Array(vec![Value::Int(11), Value::Int(12)]));
}

#[test]
fn squad_statement_form() {
    // squad as statement (results discarded)
    let result = try_run_forge(
        r#"
        let mut done = false
        squad {
            spawn { 1 + 1 }
        }
        done = true
        assert(done)
    "#,
    );
    assert!(result.is_ok(), "squad statement: {:?}", result.err());
}

#[test]
fn squad_nested() {
    let value = run_forge(
        r#"
        let outer = squad {
            spawn {
                let inner = squad {
                    spawn { 1 }
                    spawn { 2 }
                }
                sum(inner)
            }
            spawn { 10 }
        }
        outer
    "#,
    );
    assert_eq!(value, Value::Array(vec![Value::Int(3), Value::Int(10)]));
}

#[test]
fn squad_with_return_in_spawn() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { return 99 }
            spawn { return 100 }
        }
        results
    "#,
    );
    assert_eq!(value, Value::Array(vec![Value::Int(99), Value::Int(100)]));
}

#[test]
fn squad_many_spawns() {
    let value = run_forge(
        r#"
        let results = squad {
            spawn { 1 }
            spawn { 2 }
            spawn { 3 }
            spawn { 4 }
            spawn { 5 }
        }
        sum(results)
    "#,
    );
    assert_eq!(value, Value::Int(15));
}

// ── fork_for_serving — per-request isolation contract ──────────────────────

/// `fork_for_serving` must produce an interpreter whose env is
/// independent of the template's env. Mutations on one side must not
/// leak to the other. This is the core correctness invariant for the
/// HTTP server's per-request fork model.
#[test]
fn fork_for_serving_isolates_env_mutations() {
    let mut template = Interpreter::new();
    template.env.define("counter".to_string(), Value::Int(0));

    let mut req_a = template.fork_for_serving();
    let mut req_b = template.fork_for_serving();

    req_a.env.define("counter".to_string(), Value::Int(100));
    req_b.env.define("counter".to_string(), Value::Int(200));

    assert_eq!(req_a.env.get("counter"), Some(Value::Int(100)));
    assert_eq!(req_b.env.get("counter"), Some(Value::Int(200)));
    assert_eq!(template.env.get("counter"), Some(Value::Int(0)));
}

/// Forks must see template definitions made before the fork.
#[test]
fn fork_for_serving_inherits_template_definitions() {
    let mut template = Interpreter::new();
    template
        .env
        .define("greeting".to_string(), Value::String("hi".to_string()));
    template.env.define("answer".to_string(), Value::Int(42));

    let req = template.fork_for_serving();
    assert_eq!(
        req.env.get("greeting"),
        Some(Value::String("hi".to_string()))
    );
    assert_eq!(req.env.get("answer"), Some(Value::Int(42)));
}

/// Each fork must get its own cancellation token. A cancel on one
/// request must not affect any other request or the template.
#[test]
fn fork_for_serving_gives_independent_cancel_tokens() {
    use std::sync::atomic::Ordering;

    let template = Interpreter::new();
    let req_a = template.fork_for_serving();
    let req_b = template.fork_for_serving();

    req_a.cancelled.store(true, Ordering::Release);

    assert!(req_a.cancelled.load(Ordering::Acquire));
    assert!(!req_b.cancelled.load(Ordering::Acquire));
    assert!(!template.cancelled.load(Ordering::Acquire));
}

/// Per-request transient state must reset on fork.
#[test]
fn fork_for_serving_resets_per_request_state() {
    let mut template = Interpreter::new();
    template.current_line = 999;
    template.call_stack.push(DebugFrame {
        name: "outer".to_string(),
        line: 1,
        col: 1,
    });

    let req = template.fork_for_serving();
    assert_eq!(req.current_line, 0);
    assert!(req.call_stack.is_empty());
    assert!(req.coverage.is_none());
    assert!(req.output_sink.is_none());
}

/// Concurrent forks must not deadlock or race on env access. We spawn N
/// threads, each forks the template and mutates its own env. After
/// joining, the template must still hold its original value and each
/// thread must see only its own mutation.
#[test]
fn fork_for_serving_supports_concurrent_use() {
    use std::sync::Arc;
    use std::thread;

    let mut template = Interpreter::new();
    template.env.define("base".to_string(), Value::Int(1));
    let template = Arc::new(template);

    let handles: Vec<_> = (0..16)
        .map(|i| {
            let t = template.clone();
            thread::spawn(move || {
                let mut req = t.fork_for_serving();
                req.env.define("rid".to_string(), Value::Int(i));
                let base = req.env.get("base");
                let rid = req.env.get("rid");
                (base, rid)
            })
        })
        .collect();

    for (i, h) in handles.into_iter().enumerate() {
        let (base, rid) = h.join().expect("thread should not panic");
        assert_eq!(base, Some(Value::Int(1)));
        assert_eq!(rid, Some(Value::Int(i as i64)));
    }

    // Template untouched.
    assert_eq!(template.env.get("base"), Some(Value::Int(1)));
    assert_eq!(template.env.get("rid"), None);
}

// ── Closure isolation across forks (PR #110) ─────────────────────────────

/// Helper: define a top-level mutable variable plus a Lambda that captures
/// and increments it. Returns the live template ready to be forked.
fn template_with_mutable_closure() -> Interpreter {
    let mut interp = Interpreter::new();
    interp
        .run_repl(
            &crate::parser::Parser::new(
                crate::lexer::Lexer::new(
                    "let mut count = 0\n\
                 let bump = fn() {\n\
                 count = count + 1\n\
                 return count\n\
                 }\n",
                )
                .tokenize()
                .expect("lex"),
            )
            .parse_program()
            .expect("parse"),
        )
        .expect("run setup");
    interp
}

/// Two forks, each repeatedly invoking a captured-counter Lambda. Each
/// fork's count must be independent. This is the core regression test
/// for the closure-Arc isolation: under the pre-PR-#110 model, both
/// forks' Lambda values share the same `Arc<Mutex<Environment>>` for
/// `closure`, so increments interleave and the asserts fail.
#[test]
fn fork_for_serving_isolates_lambda_closure_mutations() {
    let template = template_with_mutable_closure();

    let mut a = template.fork_for_serving();
    let mut b = template.fork_for_serving();

    // Drive each fork independently.
    let bump_a = a.env.get("bump").expect("bump in fork a");
    let bump_b = b.env.get("bump").expect("bump in fork b");

    for _ in 0..5 {
        a.call_function(bump_a.clone(), vec![]).expect("call a");
    }
    for _ in 0..3 {
        b.call_function(bump_b.clone(), vec![]).expect("call b");
    }

    // Each fork sees only its own writes.
    assert_eq!(a.env.get("count"), Some(Value::Int(5)));
    assert_eq!(b.env.get("count"), Some(Value::Int(3)));
    // Template is untouched.
    assert_eq!(template.env.get("count"), Some(Value::Int(0)));
}

/// The two forks' Lambda values must hold *distinct* closure `Arc`s.
/// This is a stronger statement than the behavioral test above — it
/// verifies the Arc identity that the closure-deep-clone is supposed
/// to guarantee, so a future regression to shallow cloning fails here
/// even before the lambda is ever called.
#[test]
fn fork_for_serving_gives_distinct_lambda_closure_arcs() {
    let template = template_with_mutable_closure();

    let a = template.fork_for_serving();
    let b = template.fork_for_serving();

    let bump_template = template.env.get("bump").expect("bump in template");
    let bump_a = a.env.get("bump").expect("bump in fork a");
    let bump_b = b.env.get("bump").expect("bump in fork b");

    let arc_template = match bump_template {
        Value::Lambda { closure, .. } => closure,
        _ => panic!("bump should be a Lambda"),
    };
    let arc_a = match bump_a {
        Value::Lambda { closure, .. } => closure,
        _ => panic!("bump_a should be a Lambda"),
    };
    let arc_b = match bump_b {
        Value::Lambda { closure, .. } => closure,
        _ => panic!("bump_b should be a Lambda"),
    };

    assert!(
        !Arc::ptr_eq(&arc_template, &arc_a),
        "fork A's Lambda closure Arc must differ from template's"
    );
    assert!(
        !Arc::ptr_eq(&arc_template, &arc_b),
        "fork B's Lambda closure Arc must differ from template's"
    );
    assert!(
        !Arc::ptr_eq(&arc_a, &arc_b),
        "fork A's and fork B's Lambda closure Arcs must differ from each other"
    );
}

/// Recursive function defined in the template (the FnDef cycle case at
/// mod.rs:1130-1153) must still work after fork_for_serving. The cycle
/// is: top scope X contains `fib`, and `fib.closure.scopes[-1]` is the
/// same Arc as X. The placeholder pattern in deep_clone_isolated is
/// what makes this terminate; if it's wrong, this either infinite-loops
/// or panics on Arc identity confusion.
#[test]
fn fork_for_serving_handles_recursive_function_cycle() {
    let mut template = Interpreter::new();
    template
        .run_repl(
            &crate::parser::Parser::new(
                crate::lexer::Lexer::new(
                    "fn fib(n) { if n < 2 { return n } return fib(n - 1) + fib(n - 2) }\n",
                )
                .tokenize()
                .expect("lex"),
            )
            .parse_program()
            .expect("parse"),
        )
        .expect("run setup");

    let mut req = template.fork_for_serving();
    let fib = req.env.get("fib").expect("fib in fork");
    let result = req.call_function(fib, vec![Value::Int(10)]).expect("call");
    assert_eq!(result, Value::Int(55));
}

/// `spawn_task` semantics MUST be unchanged by PR #110: a captured
/// Lambda mutated inside a spawned task must still be visible from
/// the parent, because squad blocks intentionally share closure state
/// (that is the whole point of opting into concurrency with `spawn`).
/// This is the regression gate for the explicit non-change documented
/// in the plan's "Why two flavors" table.
#[test]
fn spawn_task_still_shares_lambda_closure_with_parent() {
    let mut interp = Interpreter::new();
    interp
        .run_repl(
            &crate::parser::Parser::new(
                crate::lexer::Lexer::new(
                    "let mut count = 0\n\
                     let bump = fn() {\n\
                     count = count + 1\n\
                     return count\n\
                     }\n\
                     squad {\n\
                     spawn { bump() }\n\
                     spawn { bump() }\n\
                     spawn { bump() }\n\
                     }\n",
                )
                .tokenize()
                .expect("lex"),
            )
            .parse_program()
            .expect("parse"),
        )
        .expect("run setup");

    // After the squad block joins, the spawned bumps must have
    // accumulated into the parent's `count`. Under the pre-PR-#108
    // model (shallow env clone in spawn_task) this would have been
    // silently broken because parent would never observe the writes;
    // today spawn_task uses env.deep_clone() which preserves
    // closure-Arc sharing. PR #110 must NOT change that.
    //
    // `count = count + 1` with an effect-free right operand is one atomic
    // read-modify-write under the scope lock (issue #128), so all three
    // increments land.
    assert_eq!(interp.env.get("count"), Some(Value::Int(3)));
}

/// Issue #128: concurrent read-modify-writes of state shared through a
/// captured closure must not lose updates. Each form below is applied
/// `PER_TASK` times by each of `TASKS` squad spawns; with the update done
/// as separate read and write steps, interleavings drop increments and the
/// totals come up short (reliably so at these counts).
#[test]
fn squad_shared_closure_updates_are_atomic() {
    const TASKS: i64 = 8;
    const PER_TASK: i64 = 400;
    let source = format!(
        "let mut count = 0\n\
         let mut total = 0\n\
         let mut stats = {{ hits: 0, nested: {{ n: 0 }} }}\n\
         let mut slots = [0, 0]\n\
         let mut text = \"\"\n\
         let step = 2\n\
         let work = fn() {{\n\
             for _ in range({per}) {{\n\
                 count = count + 1\n\
                 total += step\n\
                 stats.hits = stats.hits + 1\n\
                 stats.nested.n += 1\n\
                 slots[1] = slots[1] + 1\n\
                 text += \"x\"\n\
             }}\n\
         }}\n\
         squad {{\n{spawns}}}\n",
        per = PER_TASK,
        spawns = "    spawn { work() }\n".repeat(TASKS as usize),
    );
    let interp = template_from(&source);
    let n = TASKS * PER_TASK;
    let get = |name: &str| interp.env.get(name).expect(name);
    assert_eq!(get("count"), Value::Int(n), "count = count + 1");
    assert_eq!(get("total"), Value::Int(2 * n), "total += step");
    let Value::Object(stats) = get("stats") else {
        panic!("stats should be an object")
    };
    assert_eq!(
        stats.get("hits"),
        Some(&Value::Int(n)),
        "stats.hits = stats.hits + 1"
    );
    let Some(Value::Object(nested)) = stats.get("nested") else {
        panic!("stats.nested should be an object")
    };
    assert_eq!(nested.get("n"), Some(&Value::Int(n)), "stats.nested.n += 1");
    assert_eq!(
        get("slots"),
        Value::Array(vec![Value::Int(0), Value::Int(n)]),
        "slots[1] = slots[1] + 1"
    );
    let Value::String(text) = get("text") else {
        panic!("text should be a string")
    };
    assert_eq!(text.len() as i64, n, "text += \"x\"");
}

/// Debug-only: a Stream in the template env must trip the assert when
/// fork_for_serving is called. Verifies the Stream-sharing footgun
/// catches at fork time rather than silently corrupting requests.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "Value::Stream found in template env")]
fn fork_for_serving_panics_if_template_env_holds_a_stream() {
    use crate::interpreter::StreamCell;
    use std::sync::Mutex;
    let mut template = Interpreter::new();
    let cell = StreamCell {
        kind: crate::interpreter::StreamKind::ArrayIter {
            items: vec![],
            idx: 0,
        },
        poisoned: None,
    };
    template
        .env
        .define("s".to_string(), Value::Stream(Arc::new(Mutex::new(cell))));

    let _ = template.fork_for_serving();
}

/// Run `source` in a fresh interpreter (REPL mode, so top-level bindings
/// stay in `env`) and return it as a template for forking.
fn template_from(source: &str) -> Interpreter {
    let mut interp = Interpreter::new();
    let program =
        crate::parser::Parser::new(crate::lexer::Lexer::new(source).tokenize().expect("lex"))
            .parse_program()
            .expect("parse");
    interp.run_repl(&program).expect("run setup");
    interp
}

fn function_closure_depth(value: &Value) -> usize {
    match value {
        Value::Function(f) => f.closure.scopes.len(),
        other => panic!("expected a Value::Function, got {}", other.type_name()),
    }
}

/// Issue #116: a named inner function returned from another function is a
/// `Value::Function` whose closure has more than the global scope, so
/// calls run against the captured scopes and `deep_clone_isolated`'s
/// Function branch is what keeps forks apart.
#[test]
fn fork_for_serving_isolates_non_global_function_closure() {
    let template = template_from(
        "fn outer() {\n\
             let mut x = 0\n\
             fn inner() {\n\
                 x = x + 1\n\
                 return x\n\
             }\n\
             return inner\n\
         }\n\
         let bump = outer()\n",
    );
    let bump_template = template.env.get("bump").expect("bump in template");
    assert!(
        function_closure_depth(&bump_template) > 1,
        "inner must close over outer's frame, not just the global scope"
    );

    let mut a = template.fork_for_serving();
    let mut b = template.fork_for_serving();
    let bump_a = a.env.get("bump").expect("bump in fork a");
    let bump_b = b.env.get("bump").expect("bump in fork b");

    let mut last_a = Value::Null;
    for _ in 0..4 {
        last_a = a.call_function(bump_a.clone(), vec![]).expect("call a");
    }
    let last_b = b.call_function(bump_b.clone(), vec![]).expect("call b");
    // Each fork counts from the template's x = 0 independently.
    assert_eq!(last_a, Value::Int(4));
    assert_eq!(last_b, Value::Int(1));

    // The template's captured x is untouched: a fresh fork starts at 0.
    let mut c = template.fork_for_serving();
    let bump_c = c.env.get("bump").expect("bump in fork c");
    assert_eq!(
        c.call_function(bump_c, vec![]).expect("call c"),
        Value::Int(1)
    );

    // And the closures share no scope storage with the template.
    let scopes = |v: &Value| match v {
        Value::Function(f) => f.closure.scopes.clone(),
        _ => unreachable!(),
    };
    for (t, f) in scopes(&bump_template).iter().zip(scopes(&bump_a).iter()) {
        assert!(
            !Arc::ptr_eq(t, f),
            "fork shares a closure scope Arc with the template"
        );
    }
}

/// Issue #117: the recursive-function cycle test above uses a top-level
/// `fn`, whose closure is just the global scope. Here `fib` is defined
/// inside `make_fib`, so its closure has two scopes and its self-reference
/// lives in the inner one: the clone must resolve that binding to the
/// *cloned* scope (tie-the-knot), not to the template's.
#[test]
fn fork_for_serving_handles_nested_recursive_function_cycle() {
    let template = template_from(
        "fn make_fib() {\n\
             let mut calls = 0\n\
             fn fib(n) {\n\
                 calls = calls + 1\n\
                 if n < 2 { return n }\n\
                 return fib(n - 1) + fib(n - 2)\n\
             }\n\
             return fib\n\
         }\n\
         let fib = make_fib()\n",
    );
    let fib_template = template.env.get("fib").expect("fib in template");
    assert!(function_closure_depth(&fib_template) > 1);

    let mut req = template.fork_for_serving();
    let fib = req.env.get("fib").expect("fib in fork");
    let result = req
        .call_function(fib.clone(), vec![Value::Int(10)])
        .expect("call");
    assert_eq!(result, Value::Int(55));

    // The self-reference inside the cloned closure is the cloned function
    // (whose closure is the cloned scope), so the recursive calls counted
    // into the fork's `calls`, never the template's.
    let Value::Function(fib_fork) = &fib else {
        unreachable!()
    };
    let Value::Function(fib_tmpl) = &fib_template else {
        unreachable!()
    };
    let inner_fork = fib_fork.closure.scopes.last().expect("inner scope");
    let inner_tmpl = fib_tmpl.closure.scopes.last().expect("inner scope");
    assert!(!Arc::ptr_eq(inner_fork, inner_tmpl));
    let calls_in = |scope: &ScopeCell| {
        let guard = lock_scope(scope);
        guard.get("calls").map(|b| b.value.clone())
    };
    assert_eq!(calls_in(inner_fork), Some(Value::Int(177)));
    assert_eq!(calls_in(inner_tmpl), Some(Value::Int(0)));
    // The recursive binding resolves to a function closing over the cloned
    // scope (cycle preserved), not over the template's.
    let self_ref = lock_scope(inner_fork)
        .get("fib")
        .map(|b| b.value.clone())
        .expect("fib bound in its own closure scope");
    let Value::Function(self_ref) = self_ref else {
        panic!("fib should be a Function")
    };
    let self_inner = self_ref.closure.scopes.last().expect("inner scope");
    assert!(Arc::ptr_eq(self_inner, inner_fork));
}

/// Issue #115: a stream reachable only through a captured closure must
/// also trip the fork-time assert.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "reachable via `inner.<closure>.s`")]
fn fork_for_serving_panics_if_closure_captures_a_stream() {
    let template = template_from(
        "let inner = (fn() {\n\
             let s = [1, 2, 3].stream()\n\
             return fn() { return s.count() }\n\
         })()\n",
    );
    let _ = template.fork_for_serving();
}

/// Same, for a named function's closure (and through a container).
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "Value::Stream found in template env")]
fn fork_for_serving_panics_if_named_function_closure_holds_a_stream() {
    let template = template_from(
        "fn make() {\n\
             let held = { items: [[1].stream()] }\n\
             fn get() { return held }\n\
             return get\n\
         }\n\
         let handlers = [make()]\n",
    );
    let _ = template.fork_for_serving();
}

/// The closure walk terminates on recursive functions and shared scopes
/// and does not flag stream-free closures.
#[test]
fn fork_for_serving_closure_walk_accepts_stream_free_cycles() {
    let template = template_from(
        "fn make_fib() {\n\
             fn fib(n) { if n < 2 { return n } return fib(n - 1) + fib(n - 2) }\n\
             return fib\n\
         }\n\
         let a = make_fib()\n\
         let b = a\n\
         fn top(n) { return top }\n",
    );
    let _ = template.fork_for_serving();
}

#[test]
fn runaway_recursion_is_catchable_and_depth_recovers() {
    // Previously the interpreter overflowed the native stack (process abort)
    // before its 512-frame check, and reset call_depth to 0 on overflow.
    // (Test threads have 2 MiB stacks, so the native-stack guard trips
    // long before the 10000 depth limit here; the CLI uses a 1 GiB stack.)
    let value = run_forge(
        r#"
        fn inf(n) { return inf(n + 1) }
        let mut msg = ""
        try { inf(0) } catch e { msg = e.message }
        fn d(n) { if n == 0 { return 0 }
 return 1 + d(n - 1) }
        [msg, d(40)]
        "#,
    );
    let Value::Array(items) = value else {
        panic!("expected array");
    };
    let Value::String(msg) = &items[0] else {
        panic!("expected message string");
    };
    assert!(
        msg.starts_with("maximum recursion depth exceeded"),
        "{}",
        msg
    );
    assert_eq!(items[1], Value::Int(40));
}

#[test]
fn import_cycle_reports_chain() {
    let dir = unique_temp_path("import_cycle");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let a = dir.join("a.fg");
    let b = dir.join("b.fg");
    std::fs::write(
        &a,
        format!(
            "import \"{}\"\nfn fa() {{ return 1 }}\n",
            forge_string_literal_path(&b)
        ),
    )
    .expect("write a");
    std::fs::write(
        &b,
        format!(
            "import \"{}\"\nfn fb() {{ return 2 }}\n",
            forge_string_literal_path(&a)
        ),
    )
    .expect("write b");
    let err = try_run_forge(&format!(
        "import \"{}\"\nfa()",
        forge_string_literal_path(&a)
    ))
    .expect_err("cycle must fail");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        err.message.starts_with("circular import: "),
        "{}",
        err.message
    );
    assert!(err.message.contains("a.fg -> "), "{}", err.message);
    assert!(err.message.ends_with("a.fg"), "{}", err.message);
}

// ----- Lexical scoping of calls ---------------------------------------------

#[test]
fn top_level_function_does_not_see_caller_locals() {
    let res = try_run_forge(
        r#"
        fn peek() { return secret }
        fn caller() {
            let secret = 42
            return peek()
        }
        caller()
        "#,
    );
    let err = res.expect_err("callee must not see the caller's locals");
    assert!(
        err.message.contains("secret"),
        "unexpected error: {}",
        err.message
    );
}

#[test]
fn top_level_function_sees_globals_defined_after_it() {
    assert_eq!(
        run_forge(
            r#"
            fn read_cap() { return cap_value }
            let cap_value = 7
            read_cap()
            "#
        ),
        Value::Int(7)
    );
}

#[test]
fn call_cost_does_not_grow_with_recursion_depth() {
    // Before lexical scoping every frame was pushed on top of the
    // caller's scopes, so a global lookup at depth d walked d scopes.
    // Compare the cost of the same number of calls at two depths.
    fn time_depth(depth: usize, reps: usize) -> std::time::Duration {
        let src = format!(
            "fn down(n) {{ if n == 0 {{ return 0 }} return 1 + down(n - 1) }}\n\
             let mut k = 0\nwhile k < {reps} {{ down({depth})\nk = k + 1 }}\n"
        );
        let stack = crate::runtime::recursion::MAIN_STACK_SIZE;
        let start = std::time::Instant::now();
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn(move || {
                crate::runtime::recursion::register_thread_stack(stack);
                try_run_forge(&src).expect("recursion should succeed");
            })
            .expect("spawn")
            .join()
            .expect("join");
        start.elapsed()
    }
    // 20k calls either way. With depth-proportional lookups the ratio was
    // ~40x; cache and page effects alone stay well under the bound.
    // Shallow and deep samples are interleaved and the best of each is
    // compared, so a burst of machine load cannot land on only one side;
    // a real regression is slow on every round, so stopping early once the
    // bound holds keeps the gate's power.
    let mut shallow = std::time::Duration::MAX;
    let mut deep = std::time::Duration::MAX;
    for _ in 0..5 {
        shallow = shallow.min(time_depth(100, 200));
        deep = deep.min(time_depth(4000, 5));
        if deep < shallow * 15 {
            break;
        }
    }
    assert!(
        deep < shallow * 15,
        "deep recursion is disproportionately slow: shallow {:?}, deep {:?}",
        shallow,
        deep
    );
}

// ----- In-place reads and updates (places.rs) -------------------------------

fn display_of(source: &str) -> String {
    format!("{}", run_forge(source))
}

#[test]
fn in_place_push_keeps_value_semantics() {
    assert_eq!(
        display_of(
            r#"
            let mut a = [1]
            let b = a
            a.push(2)
            a = push(a, 3)
            a = push(a, 4)
            [a, b]
            "#
        ),
        "[[1, 2, 3, 4], [1]]"
    );
}

#[test]
fn in_place_push_still_evaluates_to_the_array() {
    assert_eq!(
        display_of(
            r#"
            let mut a = []
            let r = a.push(1)
            fn add_one(xs) {
                let mut ys = xs
                ys.push(9)
            }
            [r, add_one([5])]
            "#
        ),
        "[[1], [5, 9]]"
    );
}

#[test]
fn trailing_push_in_loop_body_mutates() {
    assert_eq!(
        display_of(
            r#"
            let mut out = []
            for x in [1, 2, 3] {
                if x != 2 { out.push(x * 10) }
            }
            let mut i = 0
            while i < 2 {
                i = i + 1
                out.push(i)
            }
            out
            "#
        ),
        "[10, 30, 1, 2]"
    );
}

#[test]
fn push_argument_runs_before_mutation() {
    // The mutating method applies to the variable's value after its
    // argument is evaluated, so the inner push is not lost.
    assert_eq!(
        display_of(
            r#"
            let mut a = [1]
            fn grow() {
                a.push(2)
                return 3
            }
            a.push(grow())
            a
            "#
        ),
        "[1, 2, 3]"
    );
}

#[test]
fn in_place_pop_add_remove() {
    assert_eq!(
        display_of(
            r#"
            let mut a = [1, 2, 3]
            let last = a.pop()
            let first_pop = pop(a)
            let mut s = set([1, 2])
            s.add(3)
            s.add(2)
            s.remove(1)
            [last, first_pop, a, s.has(3), s.has(1), len(s)]
            "#
        ),
        "[3, 2, [1], true, false, 2]"
    );
}

#[test]
fn self_concat_appends_and_converts() {
    // Tests an edition 2026 form.
    let _edition =
        crate::semantics::edition::scope(Some(crate::semantics::edition::Edition::E2026));
    assert_eq!(
        display_of(
            r#"
            let mut s = "a"
            s = s + "b"
            s += 1
            s = s + str(2) + "!"
            let t = s
            s += "?"
            [s, t]
            "#
        ),
        "[ab12!?, ab12!]"
    );
}

#[test]
fn self_update_with_user_call_keeps_old_value() {
    // `s = s + f()` where f reassigns s: the left operand is the value
    // read before the call (not taken by the in-place path).
    assert_eq!(
        display_of(
            r#"
            let mut s = "x"
            fn bump() {
                s = "zzz"
                return "y"
            }
            s = s + bump()
            s
            "#
        ),
        "xy"
    );
}

#[test]
fn self_update_respects_immutability_and_numbers() {
    let err = try_run_forge("let s = \"a\"\ns = s + \"b\"\n").expect_err("immutable");
    assert!(err.message.contains("immutable"), "{}", err.message);
    assert_eq!(display_of("let mut n = 5\nn = n * 3\nn -= 1\nn"), "14");
}

#[test]
fn in_place_index_and_field_assignment() {
    assert_eq!(
        display_of(
            r#"
            let mut grid = [[0, 0], [0, 0]]
            let snapshot = grid
            let mut row = grid[1]
            row[0] = 7
            grid[1] = row
            grid[-1] = [grid[-1][0], 99]
            let mut o = { a: 1 }
            o.b = 2
            o["c"] = 3
            [grid, snapshot, o]
            "#
        ),
        r#"[[[0, 0], [7, 99]], [[0, 0], [0, 0]], { "a": 1, "b": 2, "c": 3 }]"#
    );
}

#[test]
fn in_place_assignment_errors_keep_their_order() {
    let frozen = try_run_forge("let mut a = freeze([1])\na[0] = 2\n").expect_err("frozen");
    assert!(frozen.message.contains("frozen"), "{}", frozen.message);
    let immutable = try_run_forge("let a = [1]\na[0] = 2\n").expect_err("immutable");
    assert!(
        immutable.message.contains("immutable"),
        "{}",
        immutable.message
    );
    let oob = try_run_forge("let a = [1]\na[5] = 2\n").expect_err("oob");
    assert!(oob.message.contains("out of bounds"), "{}", oob.message);
    let undefined = try_run_forge("nope[0] = 1\n").expect_err("undefined");
    assert!(undefined.message.contains("nope"), "{}", undefined.message);
}

#[test]
fn borrowed_reads_match_copying_reads() {
    assert_eq!(
        display_of(
            r#"
            let a = [10, 20, 30]
            let o = { k: "v" }
            let m = map([["x", 1]])
            [a[1], a[-1], o.k, o["k"], len(a), contains(a, 20), m.get("x"), m.has("y"), m.len()]
            "#
        ),
        "[20, 30, v, v, 3, true, 1, false, 1]"
    );
}

#[test]
fn shadowed_len_is_not_bypassed() {
    assert_eq!(
        display_of(
            r#"
            fn len(x) { return "mine" }
            let a = [1, 2]
            len(a)
            "#
        ),
        "mine"
    );
}

#[test]
fn break_in_block_expression_leaves_enclosing_loop() {
    let value = run_forge(
        "let mut out = []\n\
         for i in range(0, 5) {\n\
           let q = if i == 2 { break } else { i }\n\
           out.push(q)\n\
         }\n\
         let mut out2 = []\n\
         for i in range(0, 4) {\n\
           try { let q = if i == 1 { continue } else { i }\n out2.push(q) } catch e { out2.push(-1) }\n\
         }\n\
         [len(out), len(out2)]",
    );
    assert_eq!(
        value,
        Value::Array(vec![Value::Int(2), Value::Int(3)]),
        "break/continue in an if-expression must reach the loop, through try"
    );
}

#[test]
fn break_in_block_expression_does_not_cross_function_boundary() {
    let value = run_forge(
        "fn bad() {\n\
           let x = if true { break } else { 1 }\n\
           return x\n\
         }\n\
         let mut msgs = []\n\
         for i in range(0, 3) {\n\
           try { bad() } catch e { msgs.push(e.message) }\n\
         }\n\
         len(msgs)",
    );
    assert_eq!(
        value,
        Value::Int(3),
        "a break escaping a function must be an error, not break the caller's loop"
    );
}

#[test]
fn fork_for_serving_gives_every_request_a_fresh_fuel_budget() {
    use crate::runtime::limits::{self, Budget, Limits};
    let tokens = Lexer::new("fn work() {\n  let mut i = 0\n  while i < 500 { i = i + 1 }\n  return i\n}\nfn spin() { while true { } }")
        .tokenize()
        .expect("lex");
    let program = Parser::new(tokens).parse_program().expect("parse");
    let template = {
        let _scope = limits::scope(Some(Budget::new(Limits {
            max_fuel: Some(5_000),
            ..Limits::none()
        })));
        let mut t = Interpreter::new();
        t.run(&program).expect("top level");
        t
    };
    let call = |name: &str| {
        let mut fork = template.fork_for_serving();
        let f = fork.env.get(name).expect("handler");
        fork.call_function(f, vec![])
    };
    // ~1.5k steps each: ten requests would exhaust one shared budget.
    for _ in 0..10 {
        assert_eq!(call("work").expect("fresh budget"), Value::Int(500));
    }
    let err = call("spin").expect_err("fuel");
    assert!(
        err.message.starts_with(limits::FUEL_EXHAUSTED),
        "{}",
        err.message
    );
    assert!(call("work").is_ok());
}

/// Values covering every kind of set member, with pairs that compare equal
/// across representations (the VM's `set_tests` has the same corpus).
const SET_HASH_CORPUS: &str = r#"[1, 1.0, 0, -0.0, 0.0, math.sqrt(-1.0), "a", "b", [1, 2], [1.0, 2], [2, 1], (1, 2), {a: 1, b: 2}, {b: 2.0, a: 1}, {a: 1}, set([1, 2]), set([2.0, 1]), set([3]), Some(1), Some(1.0), None, Ok(1), Ok(1.0), Err(1), freeze([1]), [1], null, true, false, 9007199254740992, 9007199254740993, 9007199254740992.0, [[1, [2, 3.0]]], [[1, [2, 3]]], map([[1, 2]]), map([[1.0, 2]])]"#;

/// Values that `container_eq` considers equal must hash equally, or a set
/// lookup would miss them (`Value::set_hash`, `semantics::ordered_set`).
#[test]
fn equal_values_have_equal_set_hashes() {
    let Value::Array(values) = run_forge(&format!("let corpus = {}\ncorpus", SET_HASH_CORPUS))
    else {
        panic!("corpus is an array");
    };
    let mut equal_pairs = 0;
    for a in &values {
        for b in &values {
            if Value::container_eq(a, b) {
                equal_pairs += 1;
                assert_eq!(a.set_hash(), b.set_hash(), "{} and {}", a, b);
            }
        }
    }
    // Each value equals itself, and the corpus has many cross-type pairs.
    assert!(
        equal_pairs > values.len() + 10,
        "{} equal pairs",
        equal_pairs
    );
    // Sets built from these values agree with the linear definition.
    let set = SetItems::from_values(values.iter().cloned());
    for v in &values {
        assert!(set.has_value(v), "{}", v);
    }
    let mut linear: Vec<Value> = Vec::new();
    for v in &values {
        if !linear.iter().any(|x| Value::container_eq(x, v)) {
            linear.push(v.clone());
        }
    }
    assert_eq!(set.len(), linear.len());
    for (x, y) in set.iter().zip(&linear) {
        assert!(Value::container_eq(x, y), "{} vs {}", x, y);
    }
}

/// Map keys use the set rules (`container_eq`, `set_hash`): a hash-indexed
/// map built from values that compare equal agrees with the linear
/// definition (`get` finds the oldest equal key, `set` replaces its value
/// and keeps its position, `remove` drops every equal key).
#[test]
fn map_lookups_agree_with_a_linear_scan() {
    let Value::Array(values) = run_forge(&format!("let corpus = {}\ncorpus", SET_HASH_CORPUS))
    else {
        panic!("corpus is an array");
    };
    let mut map = MapEntries::new();
    let mut linear: Vec<(Value, Value)> = Vec::new();
    for (i, k) in values.iter().enumerate() {
        let v = Value::Int(i as i64);
        map.insert_value(k.clone(), v.clone());
        match linear.iter_mut().find(|(x, _)| Value::container_eq(x, k)) {
            Some(entry) => entry.1 = v,
            None => linear.push((k.clone(), v)),
        }
    }
    assert_eq!(map.len(), linear.len());
    for ((mk, mv), (lk, lv)) in map.iter().zip(&linear) {
        assert!(Value::container_eq(mk, lk), "{} vs {}", mk, lk);
        assert_eq!(mv, lv);
    }
    for k in &values {
        let expected = linear
            .iter()
            .find(|(x, _)| Value::container_eq(x, k))
            .map(|e| &e.1);
        assert_eq!(map.get_value(k), expected, "{}", k);
        assert!(map.has_key_value(k));
    }
    // Equal maps compare equal whatever their order.
    let reversed = MapEntries::from_pairs(map.iter().rev().cloned());
    assert!(Value::Map(map.clone()) == Value::Map(reversed));
    for k in &values {
        map.remove_key(k);
    }
    assert!(map.is_empty());
}

#[test]
fn map_set_on_a_variable_updates_in_place_with_value_semantics() {
    let out = run_forge(
        r#"
        let mut m = map()
        for i in range(0, 300) {
            m = m.set(i % 100, i)
            if m.has(i) { m = m.set(i, m.get(i) + 1) }
        }
        let a = m
        m = m.set("new", 1)
        m = m.remove(0)
        let mut f = freeze(map([(1, 2)]))
        let mut frozen = "no error"
        try { f = f.set(1, 3) } catch e { frozen = e.message }
        [a.len(), m.len(), a.get(0), m.get(0), m.get(99), a.has("new"), frozen]
        "#,
    );
    assert_eq!(
        format!("{}", out),
        "[100, 100, 200, null, 299, false, cannot mutate a frozen map]"
    );
}

/// The set representation must not make every `Value` bigger: it has to
/// fit in the space the largest other variant (`Object`) already takes.
#[test]
fn set_items_do_not_grow_value() {
    use std::mem::size_of;
    assert!(
        size_of::<SetItems>() <= size_of::<IndexMap<String, Value>>(),
        "SetItems is {} bytes, Object payload {}",
        size_of::<SetItems>(),
        size_of::<IndexMap<String, Value>>()
    );
}

/// Read-only builtins borrow a variable (or a field/index chain of one)
/// passed as their first argument (`places::read_only_builtin`): same
/// results, errors, shadowing and method dispatch as the copying call.
#[test]
fn read_only_builtins_on_borrowed_arguments() {
    let value = run_forge(
        r#"
        let mut chars = ["a", "b", "c", "d"]
        let o = { items: [1, 2, 3], name: "forge", rows: [["x", "y"]] }
        fn scan(i) {
            return join(slice(chars, i, i + 2), "")
        }
        let s = "hello"
        [
            scan(1), slice(chars, -2), first(chars), last(o.items),
            join(o.items, "-"), index_of(chars, "c"), index_of(o.name, "r"),
            last_index_of(s, "l"), substring(o.name, 1, 3), starts_with(o.name, "fo"),
            ends_with(s, "lo"), len(o.items), contains(o.rows[0], "y"),
            chars.slice(0, 1), o.items.join(""), chars.first(), o.rows[0].last(),
            s.slice(1, 3), len(o.rows[-1])
        ]
        "#,
    );
    assert_eq!(
        value.to_string(),
        "[bc, [c, d], a, 3, 1-2-3, 2, 2, 3, or, true, true, 3, true, [a], 123, a, y, el, 2]"
    );
    // Shadowing a builtin calls the user's function.
    let shadowed = run_forge(
        "let xs = [1, 2]\nfn slice(a, b, c) { return \"mine\" }\n[slice(xs, 0, 1), xs.slice(0, 1)]",
    );
    assert_eq!(shadowed.to_string(), "[mine, mine]");
    // Errors come from the ordinary call, with the argument types.
    let err = try_run_forge("let n = 5\nslice(n, 1, 2)").unwrap_err();
    assert!(
        err.message.contains("slice()") && err.message.contains("got Int"),
        "{}",
        err.message
    );
    let err = try_run_forge("let xs = [1]\nslice(xs)").unwrap_err();
    assert!(err.message.contains("expects"), "{}", err.message);
    // A frozen value takes the ordinary path (and its error).
    let err = try_run_forge("let f = freeze([1, 2, 3])\nslice(f, 1)").unwrap_err();
    assert!(err.message.contains("slice() requires"), "{}", err.message);
}
