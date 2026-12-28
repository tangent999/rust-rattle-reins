use std::io;
use std::process::{Command, Output};

fn invoke(args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_cargo-reins"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
}

fn success(args: &[&str]) -> io::Result<String> {
    let result = invoke(args)?;
    if !result.status.success() || !result.stderr.is_empty() {
        return Err(io::Error::other(format!("{args:?} returned {result:?}")));
    }
    String::from_utf8(result.stdout).map_err(io::Error::other)
}

#[test]
fn lists_six_tasks_in_both_languages() {
    let menu = success(&["prompt"]).expect("run prompt");
    assert_eq!(menu.matches("cargo reins prompt ").count(), 6);
    assert_eq!(
        menu,
        success(&["reins", "prompt", "--help"]).expect("run prompt")
    );
    let zh = success(&["reins", "prompt", "--lang", "zh"]).expect("run prompt");
    assert!(zh.contains("提示词"));
    assert_eq!(
        zh,
        success(&["--lang=zh-CN", "prompt", "--list"]).expect("run prompt")
    );
    assert_eq!(zh.matches("cargo reins prompt ").count(), 6);
    for lang in ["en", "zh"] {
        assert!(
            success(&["--help", "--lang", lang])
                .expect("run prompt")
                .contains("prompt optimize")
        );
    }
}

#[test]
fn prints_distinct_english_tasks_with_shared_acceptance_rules() {
    for (args, heading, measured) in [
        (&["optimize"][..], "# Optimize my Rust project", true),
        (
            &["optimize", "--module", "src/export"],
            "# Optimize only `src/export`",
            true,
        ),
        (&["performance"], "# Tune a measured hot path", true),
        (
            &["verify"],
            "# Verify my existing Rust project without editing it",
            false,
        ),
        (&["develop"], "# Build a Rust project", false),
        (
            &["review"],
            "# Review AI-generated Rust changes without modifying them",
            false,
        ),
    ] {
        let prompt = success(&[&["prompt"], args].concat()).expect("run prompt");
        assert_eq!(
            prompt,
            success(&[&["reins", "prompt"], args, &["--lang", "zh"]].concat()).expect("run prompt")
        );
        assert!(prompt.starts_with(heading));
        assert!(!prompt.contains("{{module}}"));
        for rule in [
            "Never run `cargo reins lock`",
            "cargo reins verify --fresh",
            "SHA-256",
        ] {
            assert!(prompt.contains(rule), "{rule} missing from {heading}");
        }
        for rule in [
            "cargo reins bench",
            "5% lower",
            "10% growth",
            "11 alternating",
        ] {
            assert_eq!(prompt.contains(rule), measured, "{rule} in {heading}");
        }
    }
}

#[test]
fn module_selection_is_literal_portable_and_does_not_require_an_existing_path() {
    let text =
        success(&["prompt", "optimize", "--module", r".\src\报告 v2\lib.rs"]).expect("run prompt");
    assert!(text.contains(r#"inspect --module "src/报告 v2/lib.rs""#));
    assert!(text.contains(r#"init --module "src/报告 v2/lib.rs" --dry-run"#));
    assert!(text.contains("--caller"));
    assert_eq!(
        success(&["prompt", "optimize", "--module", "src/a-b_1/"]).expect("run prompt"),
        success(&["prompt", "optimize", "--module", "src/a-b_1"]).expect("run prompt")
    );
}

#[test]
fn invalid_scope_never_falls_back_to_project_optimization() {
    for path in [
        "",
        ".",
        "..",
        "./",
        "src/../b",
        "src//b",
        "/root",
        r"C:\src",
        r"\\server\share",
        "-p",
        "a\nb",
        "a`b",
        "a\"b",
        "$(cmd)",
        "x|y",
    ] {
        let out = invoke(&["prompt", "optimize", "--module", path]).expect("run prompt");
        assert_eq!(out.status.code(), Some(1), "{path}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
    for args in [
        &["prompt", "unknown"][..],
        &["prompt", "optimize", "--module"],
        &["prompt", "optimize", "--module", "a", "--module", "b"],
        &["prompt", "verify", "--module", "src"],
        &["prompt", "review", "--force"],
        &["prompt", "performance", "extra"],
        &["prompt", "develop", "--lang", "xx"],
    ] {
        let out = invoke(args).expect("run prompt");
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
}
