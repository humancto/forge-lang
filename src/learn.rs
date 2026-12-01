use std::io::{self, Write};

const LESSONS: &[(&str, &str, &str, &str)] = &[
    (
        "Hello World",
        "Let's start with the basics. In Forge, you use 'println' to print a line.",
        r#"println("Hello, World!")"#,
        "Hello, World!",
    ),
    (
        "Variables",
        "Use 'let' to create variables. They're immutable by default.",
        r#"let name = "Forge"
println("Welcome to {name}!")"#,
        "Welcome to Forge!",
    ),
    (
        "Mutable Variables",
        "Add 'mut' to make a variable mutable, then assign to it with '='.",
        r#"let mut score = 0
score = score + 10
println("Score: {score}")"#,
        "Score: 10",
    ),
    (
        "Functions",
        "Use 'fn' to create functions.",
        r#"fn greet(name) {
    return "Hello, {name}!"
}
println(greet("Developer"))"#,
        "Hello, Developer!",
    ),
    (
        "Text Builtins",
        "String helpers are always in scope: upper, lower, and many more. Nothing to import.",
        r#"println("I'm normal")
println(upper("I'm loud!"))
println(lower("I'm quiet"))"#,
        "I'm normal\nI'M LOUD!\ni'm quiet",
    ),
    (
        "Arrays & Loops",
        "Create arrays with [...] and loop with 'for each'.",
        r#"let colors = ["red", "green", "blue"]
for each color in colors {
    println(color)
}"#,
        "red\ngreen\nblue",
    ),
    (
        "Objects",
        "Objects use { key: value } syntax, like JSON.",
        r#"let user = { name: "Alice", age: 30 }
println(user)"#,
        "{ ... }",
    ),
    (
        "Counting Loops",
        "Use 'for _ in range(n)' for counted loops; name the variable when you need the index.",
        r#"let mut count = 0
for _ in range(5) {
    count = count + 1
}
println("Count: {count}")"#,
        "Count: 5",
    ),
    (
        "Destructuring",
        "Destructure objects and arrays with 'let { a, b } = obj' and 'let [x, ...rest] = arr'.",
        r#"let user = { name: "Bob", age: 25 }
let { name, age } = user
println("Name: {name}, Age: {age}")"#,
        "Name: Bob, Age: 25",
    ),
    (
        "Error Handling",
        "Use 'try/catch' to handle errors; the caught error has a message, a type and a stable code.",
        r#"try {
    let x = 1 / 0
} catch _ { }
println("I survived a division by zero!")

try {
    let y = 1 / 0
} catch err {
    println("Caught: {err.message}")
}"#,
        "I survived...\nCaught: division by zero",
    ),
    (
        "When Guards",
        "Use 'when' for cleaner conditional logic -- unique to Forge!",
        r#"let age = 25
when age {
    < 13 -> "kid"
    < 20 -> "teen"
    < 65 -> "adult"
    else -> "senior"
}"#,
        "(evaluates to matched value)",
    ),
    (
        "HTTP & APIs",
        "Forge has built-in HTTP. Use http.get, http.post and friends, or fetch(url).",
        r#"let resp = http.get("https://httpbin.org/get")
println("Status: {resp.status}")
println("Time: {resp.time}ms")"#,
        "Status: 200\nTime: Xms",
    ),
    (
        "Terminal Colors",
        "Make your output beautiful with the term module.",
        r#"println(term.red("Error!"))
println(term.green("Success!"))
println(term.bold("Important!"))"#,
        "(colored output)",
    ),
    (
        "Testing",
        "Write tests with @test and assert, then run with 'forge test'.",
        r#"@test
fn should_add() {
    assert(1 + 1 == 2)
    assert_eq(math.sqrt(16), 4.0)
}"#,
        "(run with: forge test)",
    ),
    (
        "File I/O",
        "Read and write files with the fs module. Forge makes file operations simple.",
        r#"fs.write("hello.txt", "Hello from Forge!")
let content = fs.read("hello.txt")
println("Read: {content}")
println("Exists? {fs.exists("hello.txt")}")
fs.remove("hello.txt")
println("After delete: {fs.exists("hello.txt")}")
"#,
        "Read: Hello from Forge!\nExists? true\nAfter delete: false",
    ),
    (
        "Data Processing",
        "Use map, filter, and reduce to transform data — functional programming in Forge.",
        r#"let people = [
    { name: "Alice", age: 30 },
    { name: "Bob", age: 17 },
    { name: "Charlie", age: 25 }
]
let adults = filter(people, fn(p) { return p.age >= 18 })
let names = map(adults, fn(p) { return p.name })
println(join(names, ", "))"#,
        "Alice, Charlie",
    ),
    (
        "Database",
        "Forge has built-in SQLite. Open a database, create tables, and query with parameters.",
        r#"db.open(":memory:")
db.execute("CREATE TABLE users (name TEXT, age INT)")
db.execute("INSERT INTO users VALUES (?, ?)", ["Alice", 30])
db.execute("INSERT INTO users VALUES (?, ?)", ["Bob", 25])
let rows = db.query("SELECT * FROM users")
for each row in rows {
    println("{row.name} is {row.age}")
}
db.close()"#,
        "Alice is 30\nBob is 25",
    ),
    (
        "Shell & System",
        "Run shell commands and interact with the system — perfect for scripting.",
        r#"let user = sh("whoami")
println("User: {user}")
println("Command works? {sh_ok("echo test")}")
let dir = cwd()
println("Directory: {dir}")
let sh_path = which("sh")
println("sh is at: {sh_path}")"#,
        "(your user, true, current dir, sh path)",
    ),
    (
        "Channels & Spawn",
        "Forge has built-in concurrency with spawn (background tasks) and channels (communication).",
        r#"let ch = channel()
spawn {
    send(ch, "Hello from background!")
}
let msg = receive(ch)
println(msg)

let handle = spawn { return 21 * 2 }
let result = await handle
println("Computed: {result}")"#,
        "Hello from background!\nComputed: 42",
    ),
    (
        "Pattern Matching & ADTs",
        "Define custom types with ADTs and use match for type-safe branching.",
        r#"type Shape = Circle(Float) | Square(Float)

fn area(s) {
    match s {
        Circle(r) => return 3.14 * r * r
        Square(side) => return side * side
    }
}
println(area(Circle(5.0)))
println(area(Square(4.0)))"#,
        "78.5\n16",
    ),
    (
        "Result & Option",
        "Use Result (Ok/Err) and Option (Some/None) for safe error handling.",
        r#"let greeting = Ok("Hello!")
let missing = Err("not found")
println("Ok? {is_ok(greeting)}")
println("Value: {unwrap(greeting)}")
let fallback = unwrap_or(missing, "default")
println("Fallback: {fallback}")

let name = Some("Alice")
let empty = None
println("Has name? {is_some(name)}")
let name_val = unwrap_or(empty, "nobody")
println("Empty becomes: {name_val}")"#,
        "Ok? true\nValue: Hello!\nFallback: default\nHas name? true\nEmpty becomes: nobody",
    ),
    (
        "String Processing",
        "Split, join, replace, and search strings with built-in functions and regex.",
        r#"let text = "Hello, World!"
let parts = split(text, ", ")
println("Parts: {parts}")
println(replace(text, "World", "Forge"))
println("Starts with Hello? {starts_with(text, "Hello")}")
println("Length: {len(text)}")

let found = regex.find("Order #42 shipped", "\\d+")
println("Found number: {found}")"#,
        "Parts: [Hello, World!]\nHello, Forge!\nStarts with Hello? true\nLength: 13\nFound number: 42",
    ),
    (
        "String Transformations",
        "Forge has built-in case conversion, slugification, and text manipulation.",
        r#"println(slugify("Hello World! @2024"))
println(snake_case("myAPIKey"))
println(camel_case("hello_world"))
println(capitalize("hello"))
println(title("the quick fox"))
println(pad_start("42", 6, "0"))
println(repeat_str("-", 20))"#,
        "hello-world-2024\nmy_api_key\nhelloWorld\nHello\nThe Quick Fox\n000042\n--------------------",
    ),
    (
        "Collection Power Tools",
        "Sum, filter, group, chunk, zip, flatten — process data like a pro.",
        r#"let nums = [1, 2, 3, 4, 5, 6]
println("Sum: {sum(nums)}")
println("Min: {min_of(nums)}, Max: {max_of(nums)}")
println("Any > 5? {any(nums, fn(x) { return x > 5 })}")
println("All > 0? {all(nums, fn(x) { return x > 0 })}")
println("Unique: {unique([1, 1, 2, 2, 3])}")
println("Chunks: {chunk(nums, 2)}")

let groups = group_by(nums, fn(x) {
    if x % 2 == 0 { return "even" }
    return "odd"
})
println("Even: {groups.even}")
println("Odd: {groups.odd}")"#,
        "Sum: 21\nMin: 1, Max: 6\nAny > 5? true\nAll > 0? true\nUnique: [1, 2, 3]\nChunks: [[1, 2], [3, 4], [5, 6]]\nEven: [2, 4, 6]\nOdd: [1, 3, 5]",
    ),
    (
        "Assertions",
        "Check your work: assert, assert_eq and assert_throws stop the program when something is wrong.",
        r#"let x = 42
// eprintln writes to stderr, apart from the program's output
eprintln("x is {x}")

assert(1 + 1 == 2, "math is broken")
assert_eq(len("hello"), 5)

// assert_throws passes when the function fails
assert_throws(fn() {
    let oops = 1 / 0
})

assert(!(1 > 100), "math shouldn't break")
println("all checks passed")"#,
        "x is 42\nall checks passed",
    ),
    (
        "Timing Code",
        "time.now() reads the clock; subtract two readings to time a piece of code.",
        r#"fn total_to(n) {
    let mut total = 0
    for i in range(1, n + 1) {
        total = total + i
    }
    return total
}

let started = time.now()
let answer = total_to(1000)
let finished = time.now()
println("Answer: {answer}")
println("Took a measurable time: {type(started) == type(finished)}")"#,
        "Answer: 500500\nTook a measurable time: true",
    ),
    (
        "NPC — Fake Data",
        "Generate realistic fake data instantly with the npc module — perfect for testing.",
        r#"println("Name: {npc.name()}")
println("Email: {npc.email()}")
println("User: {npc.username()}")
println("Phone: {npc.phone()}")
println("Color: {npc.color()}")
println("IP: {npc.ip()}")
println("ID: {npc.id()}")
println("Company: {npc.company()}")

// Pick random items
let foods = ["pizza", "sushi", "tacos"]
println("Dinner: {npc.pick(foods)}")

// Random number in range
println("Dice: {npc.number(1, 6)}")

// Random sentence
println(npc.sentence(5))"#,
        "(random data each run)",
    ),
    (
        "Smart Array Ops",
        "partition splits arrays by condition, diff compares objects, sample picks random items.",
        r#"// partition — split into [matches, rest]
let nums = [1, 2, 3, 4, 5, 6]
let parts = partition(nums, fn(x) { return x > 3 })
println("Big: {parts[0]}")
println("Small: {parts[1]}")

// diff — deep object comparison
let before = { name: "Alice", role: "user" }
let after = { name: "Alice", role: "admin", level: 5 }
let changes = diff(before, after)
println("Role changed: {changes.role.from} -> {changes.role.to}")
println("Level added: {changes.level.added}")

// shuffle and sample
let deck = [1, 2, 3, 4, 5]
println("Sample: {sample(deck, 2)}")
println("Shuffled: {shuffle(deck)}")"#,
        "Big: [4, 5, 6]\nSmall: [1, 2, 3]\nRole changed: user -> admin\nLevel added: 5\n(random samples)",
    ),
    (
        "Advanced Testing",
        "assert_ne, assert_throws, @skip, @before/@after hooks — professional test infrastructure.",
        r#"// assert_ne — values must NOT be equal
@test
fn test_not_equal() {
    assert_ne(1, 2)
    assert_ne("hello", "world")
}

// assert_throws — verify errors are thrown
@test
fn test_division_error() {
    assert_throws(fn() {
        let x = 1 / 0
    })
}

// @skip — temporarily disable a test
@test
@skip
fn test_wip() {
    assert(false, "not ready yet")
}

// Structured errors have .message and .type
@test
fn test_error_fields() {
    try { let x = 1 / 0 } catch err {
        assert_eq(err.type, "ArithmeticError")
        assert(contains(err.message, "zero"))
    }
}"#,
        "(run with: forge test)",
    ),
    (
        "File Path Utils",
        "Work with file paths, read lines, and explore the filesystem.",
        r#"// Path manipulation
println(fs.dirname("/home/user/file.txt"))
println(fs.basename("/home/user/file.txt"))
println(fs.join_path("/home", "user", "docs"))

// File type checks
println("Is directory? {fs.is_dir("/tmp")}")
println("Temp dir: {fs.temp_dir()}")

// Read file as lines
fs.write("/tmp/test.txt", "line1\nline2\nline3")
let lines = fs.lines("/tmp/test.txt")
println("Lines: {len(lines)}")
fs.remove("/tmp/test.txt")

// Math extras
println("Clamped: {math.clamp(150, 0, 100)}")
println("Random: {math.random_int(1, 10)}")"#,
        "/home/user\nfile.txt\n/home/user/docs\nIs directory? true\n...",
    ),
];

pub fn run_learn(lesson_num: Option<usize>) {
    if let Some(n) = lesson_num {
        if n == 0 || n > LESSONS.len() {
            crate::color::ceprintln!(
                "Lesson {} doesn't exist. There are {} lessons.",
                n,
                LESSONS.len()
            );
            return;
        }
        show_lesson(n - 1);
        return;
    }

    crate::color::cprintln!();
    crate::color::cprintln!("  \x1B[1;36m╔══════════════════════════════════════╗\x1B[0m");
    crate::color::cprintln!("  \x1B[1;36m║     Welcome to Forge Academy!        ║\x1B[0m");
    crate::color::cprintln!("  \x1B[1;36m╚══════════════════════════════════════╝\x1B[0m");
    crate::color::cprintln!();
    crate::color::cprintln!("  {} interactive lessons available:", LESSONS.len());
    crate::color::cprintln!();
    for (i, (title, _, _, _)) in LESSONS.iter().enumerate() {
        crate::color::cprintln!("    \x1B[1m{:>2}.\x1B[0m {}", i + 1, title);
    }
    crate::color::cprintln!();
    crate::color::cprintln!("  Run a lesson:  \x1B[36mforge learn <number>\x1B[0m");
    crate::color::cprintln!("  Example:       \x1B[36mforge learn 1\x1B[0m");
    crate::color::cprintln!();
}

fn show_lesson(idx: usize) {
    let (title, explanation, code, expected) = LESSONS[idx];

    crate::color::cprintln!();
    crate::color::cprintln!(
        "  \x1B[1;33m━━━ Lesson {} of {}: {} ━━━\x1B[0m",
        idx + 1,
        LESSONS.len(),
        title
    );
    crate::color::cprintln!();
    crate::color::cprintln!("  \x1B[90m{}\x1B[0m", explanation);
    crate::color::cprintln!();
    crate::color::cprintln!("  \x1B[1mCode:\x1B[0m");
    for line in code.lines() {
        crate::color::cprintln!("    \x1B[36m{}\x1B[0m", line);
    }
    crate::color::cprintln!();
    crate::color::cprintln!("  \x1B[1mExpected output:\x1B[0m");
    crate::color::cprintln!("    \x1B[32m{}\x1B[0m", expected);
    crate::color::cprintln!();

    crate::color::cprint!("  \x1B[90mPress Enter to run this code (or 'q' to quit): \x1B[0m");
    io::stdout().flush().ok();
    let mut input = String::new();
    io::stdin().read_line(&mut input).ok();
    if input.trim() == "q" {
        return;
    }

    crate::color::cprintln!();
    crate::color::cprintln!("  \x1B[1mOutput:\x1B[0m");
    crate::color::cprint!("    ");

    let mut lexer = crate::lexer::Lexer::new(code);
    let tokens = match lexer.tokenize() {
        Ok(t) => t,
        Err(e) => {
            crate::color::ceprintln!("    \x1B[31mLex error: {}\x1B[0m", e);
            return;
        }
    };
    let mut parser = crate::parser::Parser::new(tokens);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(e) => {
            crate::color::ceprintln!("    \x1B[31mParse error: {}\x1B[0m", e);
            return;
        }
    };
    let mut interp = crate::interpreter::Interpreter::new();
    match interp.run(&program) {
        Ok(_) => {}
        Err(e) => {
            crate::color::ceprintln!("    \x1B[31m{}\x1B[0m", e);
        }
    }

    crate::color::cprintln!();
    if idx + 1 < LESSONS.len() {
        crate::color::cprintln!(
            "  \x1B[90mNext lesson: \x1B[36mforge learn {}\x1B[0m",
            idx + 2
        );
    } else {
        crate::color::cprintln!(
            "  \x1B[1;32mYou've completed all lessons! You're a Forge developer now!\x1B[0m"
        );
    }
    crate::color::cprintln!();
}
