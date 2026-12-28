//! Render a task for an agent without loading a workspace or invoking any tools.
use std::io::{self, Write};
use std::process::ExitCode;

const HELP: &str = "\
Print an English Markdown prompt. Copy it into your coding agent along with your requirements.
No project, initialization or network access is required.

  cargo reins prompt optimize                 Optimize an existing Rust project
  cargo reins prompt optimize --module PATH   Limit edits to one source file or directory
  cargo reins prompt performance              Measure and tune a known hot path
  cargo reins prompt verify                   Verify an existing project without editing it
  cargo reins prompt develop                  Build a new project from requirements
  cargo reins prompt review                   Review AI changes without editing them

Use a workspace-relative path such as src/export. Printing a prompt runs no checks.";
const HELP_ZH: &str = "\
生成英文 Markdown 提示词。复制到编程助手中，再补充你的业务需求。
无需项目、初始化或联网。生成提示词不会执行检查。

  cargo reins prompt optimize                 优化已有 Rust 项目
  cargo reins prompt optimize --module 路径   只修改指定的源文件或目录
  cargo reins prompt performance              对已定位的热点测速并调优
  cargo reins prompt verify                   验收已有项目，保留源码不变
  cargo reins prompt develop                  根据需求开发新项目
  cargo reins prompt review                   审查 AI 的改动，保留源码不变

请使用相对工作区根目录的路径，例如 src/export。";

const RULES: &str = include_str!("../prompts/shared/rules.md");
const MEASURE: &str = include_str!("../prompts/shared/measure.md");

// The path goes into a quoted command in Markdown. Keep it relative and literal
// even when the prompt is copied to a different platform.
fn module_path(raw: &str) -> Option<String> {
    let path = raw.replace('\\', "/");
    let path = path
        .strip_prefix("./")
        .unwrap_or(&path)
        .trim_end_matches('/');
    if path.starts_with('-')
        || path
            .split('/')
            .any(|s| s.is_empty() || s.trim() != s || s == "." || s == "..")
        || !path
            .chars()
            .all(|c| c.is_alphanumeric() || "/._- ".contains(c))
    {
        return None;
    }
    Some(path.to_owned())
}

fn render(args: &[&str], zh: bool) -> Result<String, &'static str> {
    let (task, measure) = match args {
        [] | ["--help" | "-h" | "help" | "list" | "--list"] => {
            return Ok(if zh { HELP_ZH } else { HELP }.to_owned());
        }
        ["optimize"] => (
            include_str!("../prompts/optimize-project.md").to_owned(),
            true,
        ),
        ["optimize", "--module", raw] => {
            let path = module_path(raw).ok_or(if zh {
                "请指定工作区内的相对路径，例如 src/export。路径可用文字、数字、空格和 ._-"
            } else {
                "Use a relative module path like src/export with letters, digits, spaces or ._-"
            })?;
            (
                include_str!("../prompts/optimize-module.md").replace("{{module}}", &path),
                true,
            )
        }
        ["performance"] => (
            include_str!("../prompts/optimize-performance.md").to_owned(),
            true,
        ),
        ["verify"] => (
            include_str!("../prompts/verify-existing-project.md").to_owned(),
            false,
        ),
        ["develop"] => (
            include_str!("../prompts/develop-new-project.md").to_owned(),
            false,
        ),
        ["review"] => (
            include_str!("../prompts/review-ai-changes.md").to_owned(),
            false,
        ),
        _ => {
            return Err(if zh {
                "请运行 cargo reins prompt --lang zh 查看用法。只有 optimize 接受一个 --module 路径。"
            } else {
                "See cargo reins prompt --help. Only optimize accepts a single --module PATH."
            });
        }
    };
    let mut sections = vec![task.trim_end(), RULES.trim_end()];
    if measure {
        sections.push(MEASURE.trim_end());
    }
    Ok(sections.join("\n\n").replace("\r\n", "\n"))
}

pub(super) fn run<'a>(args: impl Iterator<Item = &'a str>, zh: bool) -> ExitCode {
    let text = match render(&args.collect::<Vec<_>>(), zh) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    match writeln!(io::stdout().lock(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("cargo reins prompt: {e}");
            ExitCode::FAILURE
        }
    }
}
