//! CLI-level checks for diagnostics and terminal hygiene: error snippets
//! name the file, piped output carries no ANSI color, block comments work.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const FORGE: &str = env!("CARGO_BIN_EXE_forge");

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("forge-cli-diag-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn forge_in(cwd: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(FORGE);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .env_remove("NO_COLOR")
        .env_remove("FORCE_COLOR")
        .env_remove("CLICOLOR_FORCE");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.output().expect("run forge")
}

#[test]
fn error_snippets_name_the_file_relative_to_cwd() {
    let dir = scratch("snippet");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/bad.fg"), "let x = 1\nsay x +\n").unwrap();
    std::fs::write(dir.join("src/boom.fg"), "let a = [1]\nprintln(a[5])\n").unwrap();

    for engine in [&["--interp"][..], &[][..]] {
        for (file, line) in [("src/bad.fg", 2), ("src/boom.fg", 2)] {
            let abs = dir.join(file).to_string_lossy().into_owned();
            let mut args = engine.to_vec();
            args.extend(["run", abs.as_str()]);
            let out = forge_in(&dir, &args, &[]);
            // Separator-neutral: Windows renders `src\bad.fg`.
            let stderr = String::from_utf8_lossy(&out.stderr).replace('\\', "/");
            assert!(!out.status.success());
            assert!(!stderr.contains("<source>"), "{}", stderr);
            assert!(
                stderr.contains(&format!("{}:{}:", file, line)),
                "expected `{}:{}:` in {:?} ({:?})",
                file,
                line,
                stderr,
                engine
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn piped_cli_output_has_no_color() {
    let dir = scratch("color");
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::write(
        dir.join("tests/a_test.fg"),
        "@test\nfn passes() {\n    assert_eq(1, 1)\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("log.fg"),
        "log.info(\"hello\")\nprintln(term.red(\"r\"))\n",
    )
    .unwrap();

    // stdout/stderr are pipes here, so no chrome may be colored...
    let out = forge_in(&dir, &["test"], &[]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("passes"), "{}", text);
    assert!(!text.contains('\x1B'), "{:?}", text);

    // ...but values a program builds on purpose keep their escape codes.
    let out = forge_in(&dir, &["run", "log.fg"], &[]);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "\x1B[31mr\x1B[0m\n");
    assert!(!String::from_utf8_lossy(&out.stderr).contains('\x1B'));

    // FORCE_COLOR re-enables chrome color; NO_COLOR wins over it.
    let forced = forge_in(&dir, &["test"], &[("FORCE_COLOR", "1")]);
    assert!(String::from_utf8_lossy(&forced.stdout).contains('\x1B'));
    let both = forge_in(&dir, &["test"], &[("FORCE_COLOR", "1"), ("NO_COLOR", "1")]);
    assert!(!String::from_utf8_lossy(&both.stdout).contains('\x1B'));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn block_comments_run_on_both_engines() {
    let dir = scratch("comments");
    std::fs::write(
        dir.join("c.fg"),
        "/* header\n   spans lines */\nlet x = /* inline */ 41\nlet y = x + 1 /* a\n b */ println(y)\n/* unterminated? no */\n",
    )
    .unwrap();
    for engine in [&["--interp"][..], &[][..]] {
        let mut args = engine.to_vec();
        args.extend(["run", "c.fg"]);
        let out = forge_in(&dir, &args, &[]);
        assert!(out.status.success(), "{:?}", out);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "42\n");
    }
    std::fs::write(dir.join("u.fg"), "println(1)\n/* never closed\nsay 2\n").unwrap();
    let out = forge_in(&dir, &["run", "u.fg"], &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(stderr.contains("unterminated block comment"), "{}", stderr);
    assert!(stderr.contains("u.fg:2:1"), "{}", stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// V2 finding 8: a runtime error inside a function is reported at the line
/// inside the callee on both engines (the VM used to name the top-level
/// call), in `--error-format json` too, and the human output ends with the
/// same call stack on both engines.
#[test]
fn runtime_errors_inside_functions_point_at_the_callee() {
    let dir = scratch("callee-line");
    let src = "fn pick(xs, i) {\n    let v = xs[i]\n    return v\n}\n\nfn outer(xs) {\n    return pick(xs, 5)\n}\n\nprintln(outer([1, 2]))\n";
    std::fs::write(dir.join("p.fg"), src).unwrap();
    let file = dir.join("p.fg").to_string_lossy().into_owned();
    for engine in [&["--interp"][..], &[][..]] {
        let mut args = engine.to_vec();
        args.extend(["--error-format", "json", "run", file.as_str()]);
        let out = forge_in(&dir, &args, &[]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        let line = stderr
            .lines()
            .find(|l| l.contains("\"code\":\"E0009\""))
            .unwrap_or_else(|| panic!("no E0009 diagnostic in {:?} ({:?})", stderr, engine));
        assert!(
            line.contains("\"line\":2") && line.contains("\"col\":5"),
            "{} ({:?})",
            line,
            engine
        );

        let mut args = engine.to_vec();
        args.extend(["run", file.as_str()]);
        let out = forge_in(&dir, &args, &[]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("p.fg:2:5"), "{} ({:?})", stderr, engine);
        assert!(
            stderr.contains("  at pick (line 2)\n  at outer (line 7)\n  at <main> (line 10)\n"),
            "{} ({:?})",
            stderr,
            engine
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// V2 finding 25: `eprintln` / `eprint` write to the process's stderr and
/// nothing else, on both engines and in both editions.
#[test]
fn eprintln_writes_to_stderr_on_both_engines() {
    let dir = scratch("eprintln");
    std::fs::write(
        dir.join("e.fg"),
        "println(\"result\")\neprintln(\"warning:\", 3)\neprint(\"x\")\neprint(\"y\\n\")\n",
    )
    .unwrap();
    for edition in ["2026", "2027"] {
        for engine in [&["--interp"][..], &[][..]] {
            let mut args = vec!["--edition", edition];
            args.extend_from_slice(engine);
            args.extend(["run", "e.fg"]);
            let out = forge_in(&dir, &args, &[]);
            assert!(out.status.success(), "{:?}", out);
            assert_eq!(String::from_utf8_lossy(&out.stdout), "result\n");
            assert_eq!(String::from_utf8_lossy(&out.stderr), "warning: 3\nxy\n");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
