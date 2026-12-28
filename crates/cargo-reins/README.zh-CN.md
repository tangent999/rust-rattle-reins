# cargo-reins

[English](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/cargo-reins/README.md) · [中文文档](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/README.zh-CN.md)

用一个 Cargo 子命令在本地验收 Rust 项目。你决定输入、预期结果、模块范围和哪些文件需要保护。工具按每个包的等级执行编译检查、测试和证明，并核对实际交付的 Release 文件。

## 安装和检查

使用 Rust 1.88 以上、Git、rustfmt 和 Clippy。请在自己的项目根目录运行。L0 不要求 Python、证明工具或远程仓库。

```sh
cargo install cargo-reins --locked
cargo reins --version
cargo reins init --dry-run --lang zh
```

审阅预览后用 `cargo reins init` 写入配置。项目中的 Agent 指令使用英文，中文终端摘要通过 `--lang zh` 开启。已有配置的项目可以直接进入验收。第一次建锁前请核对项目策略、测试和要求，只有经你明确批准才运行 `cargo reins lock` 并提交基线。

```sh
cargo reins doctor --lang zh
cargo reins check
cargo reins verify --fresh --lang zh
cargo reins report --lang zh
```

只有 verify 返回 0 才表示所选范围通过。1 表示失败，2 表示未完成。Windows 使用 WSL 执行 Kani。GNU 目标也通过 WSL 执行覆盖率与变异测试。两边的 CLI 版本须一致。

## 给 AI 布置任务

运行 `cargo reins prompt --lang zh` 查看[六套内置提示词模板](https://github.com/tangent999/rust-rattle-reins/blob/main/README.zh-CN.md#给-ai-的提示词模板)。试试 `cargo reins prompt optimize --module src/export`，把输出复制给 AI，再补充你的样本和性能目标。去掉 `--module src/export` 就是优化整个项目。已知性能瓶颈可以选 `performance`，开发新项目选 `develop`，审查改动选 `review`。

模板支持离线使用，无需先初始化项目。`cargo reins prompt verify` 生成英文提示词。要自己执行验收，请运行 `cargo reins verify`。

## 项目接入

- [选择包或检查单个模块](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/acceptance.zh-CN.md)。使用 `inspect` 定向检查，交付时仍需完整验收。
- [测速和机器码](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/performance.zh-CN.md)。Python 3.11 以上支持 bench、compare、explore、setup 和 codegen 等可选命令。只运行可信项目和程序。
- [保证范围](https://github.com/tangent999/rust-rattle-reins/blob/main/THREAT_MODEL.zh-CN.md)。证明范围限于实际规格和假设。由独立权限保管验收工具、外部锁和证据。
