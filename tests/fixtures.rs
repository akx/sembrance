//! End-to-end tests: run the `sembrance` binary on every file in
//! `tests/fixtures` and compare with `<name>.expected`.
//!
//! Regenerate the expectations with `SEMBRANCE_BLESS=1 cargo test`, then review
//! the diff.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn run(args: &[&str], stdin: &str) -> (String, String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sembrance"))
        .args(args)
        .arg("--no-config")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

fn fixtures() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e != "expected"))
        .collect();
    files.sort();
    files
}

#[test]
fn fixtures_match_expected() {
    let bless = std::env::var_os("SEMBRANCE_BLESS").is_some();
    let mut failures = Vec::new();
    for path in fixtures() {
        let name = path.file_name().unwrap().to_str().unwrap();
        let input = std::fs::read_to_string(&path).unwrap();
        let (out, err, code) = run(&["--stdin-filename", name], &input);
        assert_eq!(code, 0, "{name}: {err}");
        assert!(!err.contains("warning"), "{name}: {err}");
        let expected_path = path.with_file_name(format!("{name}.expected"));
        if bless {
            std::fs::write(&expected_path, &out).unwrap();
            continue;
        }
        let expected = std::fs::read_to_string(&expected_path).unwrap_or_else(|_| {
            panic!("{name}: missing {name}.expected; run with SEMBRANCE_BLESS=1")
        });
        if out != expected {
            failures.push(format!("{name}:\n--- expected\n{expected}\n--- got\n{out}"));
        }
        // A second pass must not change anything.
        let (again, _, _) = run(&["--stdin-filename", name], &out);
        if again != out {
            failures.push(format!("{name}: not idempotent:\n{again}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn check_and_diff_exit_codes() {
    let (_, _, code) = run(&["--check", "--syntax", "markdown"], "One. Two.\n");
    assert_eq!(code, 1);
    let (_, _, code) = run(&["--check", "--syntax", "markdown"], "One.\nTwo.\n");
    assert_eq!(code, 0);
    let (out, _, code) = run(&["--diff", "--syntax", "markdown"], "One. Two.\n");
    assert_eq!(code, 1);
    assert!(
        out.contains("-One. Two.") && out.contains("+One.\n+Two."),
        "{out}"
    );
}

#[test]
fn diff_color() {
    let diff = |var: Option<&str>| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sembrance"))
            .args(["--diff", "--syntax", "markdown", "--no-config"])
            .env_remove("NO_COLOR")
            .env_remove("CLICOLOR")
            .env_remove("CLICOLOR_FORCE")
            .envs(var.map(|v| (v, "1")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // A removed line starting with `--` must not look like a file header.
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"-- One. Two.\r\n")
            .unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    let colored = diff(Some("CLICOLOR_FORCE"));
    assert!(
        colored.contains("\x1b[1m--- a/<stdin>\x1b[0m\n"),
        "{colored:?}"
    );
    assert!(colored.contains("\x1b[36m@@ "), "{colored:?}");
    assert!(
        colored.contains("\x1b[31m--- One. Two.\x1b[0m\r\n"),
        "{colored:?}"
    );
    assert!(colored.contains("\x1b[32m+"), "{colored:?}");
    // Piped output is plain.
    let plain = diff(None);
    assert!(plain.contains("--- One. Two.\r\n"), "{plain:?}");
    assert!(!plain.contains('\x1b'), "{plain:?}");
}

#[test]
fn width_and_modes() {
    let text = "We parse the file,\nand then we rewrite it.\n";
    let (out, _, _) = run(&["--syntax", "markdown"], text);
    assert_eq!(out, text);
    let (out, _, _) = run(&["--syntax", "markdown", "--reflow"], text);
    assert_eq!(out, "We parse the file, and then we rewrite it.\n");
    let (out, _, _) = run(
        &["--syntax", "markdown", "--width", "30"],
        "We parse the file, and then we rewrite it.\n",
    );
    assert_eq!(out, "We parse the file,\nand then we rewrite it.\n");
    // Lenient: 83 columns of one clause stays whole at width 80.
    let one =
        "The formatter keeps the first sentence of each paragraph on one single output line.\n";
    let (out, _, _) = run(&["--syntax", "markdown"], one);
    assert_eq!(out.lines().count(), 2);
    let (out, _, _) = run(&["--syntax", "markdown", "--lenient"], one);
    assert_eq!(out, one);
    let (out, _, _) = run(&["--syntax", "markdown", "--lenient=2"], one);
    assert_eq!(out.lines().count(), 2);
    // Unlimited width: one sentence per line, however long.
    let long = "When it splits, the formatter rewrites every paragraph of documentation carefully, and then it checks the result twice. Next.\n";
    let expected = long.replace(" Next.", "\nNext.");
    for w in ["0", "none", "unlimited"] {
        let (out, err, code) = run(&["--syntax", "markdown", "--width", w], long);
        assert_eq!(
            (out.as_str(), code),
            (expected.as_str(), 0),
            "--width {w}: {err}"
        );
    }
    let (_, err, code) = run(&["--syntax", "markdown", "--width", "10"], long);
    assert_eq!(code, 2);
    assert!(err.contains("at least 20"), "{err}");
    let (_, err, code) = run(&["--syntax", "markdown", "--width", "wide"], long);
    assert_eq!(code, 2);
    assert!(err.contains("not a number"), "{err}");
    let (_, err, code) = run(&["--syntax", "cobol"], "x");
    assert_eq!(code, 2);
    assert!(err.contains("unknown syntax"), "{err}");
}

#[test]
fn formats_files_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let md = dir.path().join("a.md");
    let rs = dir.path().join("b.rs");
    let other = dir.path().join("c.unknown");
    std::fs::write(&md, "One. Two.\n").unwrap();
    std::fs::write(&rs, "/// One. Two.\nfn f() {}\n").unwrap();
    std::fs::write(&other, "One. Two.\n").unwrap();
    std::fs::write(
        dir.path().join("sembrance.toml"),
        "comments = \"none\"\nwidth = \"none\"\n",
    )
    .unwrap();
    let long_md = dir.path().join("long.md");
    let long = "When it splits, the formatter rewrites every paragraph of documentation carefully, and then it checks the result twice.\n";
    std::fs::write(&long_md, long).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_sembrance"))
        .arg(dir.path())
        .arg("--quiet")
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(std::fs::read_to_string(&md).unwrap(), "One.\nTwo.\n");
    // `width = "none"` in the config file: the long sentence stays whole.
    assert_eq!(std::fs::read_to_string(&long_md).unwrap(), long);
    // `--lenient` followed by a path does not take the path as its value.
    let status = Command::new(env!("CARGO_BIN_EXE_sembrance"))
        .args(["--check", "--quiet", "--lenient"])
        .arg(&md)
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    // The config file turned comments off.
    assert_eq!(
        std::fs::read_to_string(&rs).unwrap(),
        "/// One. Two.\nfn f() {}\n"
    );
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "One. Two.\n");
}
