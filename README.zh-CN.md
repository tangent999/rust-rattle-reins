# rust-rattle-reins

[English README](README.md)

**给 AI 生成的 Rust 代码套上“编译期缰绳”——将 Anthropic [Rattle](https://github.com/anthropics/rattle) 的形式化工程思想引入标准、跨平台的 Cargo / Rust 生态。**

> **项目定位**：`rust-rattle-reins` 是一个专为 **AI 编程助手** 设计的 Rust 工程底座与监管脚手架。你可以毫无负担地使用 Rust 标准库和 `crates.io` 第三方生态（**无需验证第三方库**），同时对你自己工作区内 AI 生成的每一行代码施加**不可绕过的编译期与验证期硬监管**，最大限度减少运行时崩溃、越界、溢出和逻辑 Bug。

---

## 为什么做 `rust-rattle-reins`？

Anthropic 开源的研究预览项目 [anthropics/rattle](https://github.com/anthropics/rattle) 展示了一个非常惊艳的 AI 编程范式：**人类只需审读极小的规范（Spec），AI 放手编写高性能优化代码，由机器级验证规则确保零未定义行为、零 panic、且与规范严格等价。**

但原版 Rattle 是未维护的科研原型：**仅支持 x86-64 Linux**，从源码自举需要 4~6 小时，且与 Cargo / `crates.io` 生态隔离。

`rust-rattle-reins` 将 Rattle 最核心的工程思想提炼并落地到 **100% 标准、跨平台的 Rust / Cargo** 中：

| 维度 | 原版 `anthropics/rattle` | `rust-rattle-reins` |
|---|---|---|
| **平台与 CPU 兼容性** | 仅 x86-64 Linux | **Windows / macOS / Linux**（`x86-64`、`ARM64` 全兼容） |
| **构建与生态** | Bazel 独立工具链（无 Cargo / `crates.io`） | **标准 Cargo**（自由引入 `serde`、`tokio`、`rayon` 等） |
| **第三方库验证负担** | 需 FFI 公理声明或重写 | **零负担**——规则仅监管你自己的工作区代码 |
| **编译期防呆门禁** | 对 `+`、`[i]`、`as`、`unsafe` 生成证明义务 | 不可覆盖的 **`forbid`** 死锁 lint + Typestate + 不变量 Newtype |
| **防 AI 偷懒作弊** | AnTT 内核拒绝漏洞与非法公理 | 纯 Rust 监工 `cargo reins` 拦截 `#[allow]`、`#[ignore]`、`todo!` 及偷改 Spec |
| **高性能 + 正确性** | 参考实现 + 已验证高速/SIMD 实现 | **Plain Oracle + Fast 双实现**差分对拍 + 启发式/校验器解耦 + 可选 **Miri / Kani** |

---

## 全平台兼容性

所有核心组件（`reins-contracts`、`reins-demo` 以及 `xtask` 监工命令 `cargo reins`）均使用 **零外部依赖的纯 Rust** 编写，**不依赖任何操作系统专属的 Bash/PowerShell 脚本**。

| 平台 / 架构 | `cargo reins verify`（防作弊审计 + 篡改检测 + 格式化 + Clippy `forbid` + Oracle 对拍） | `--miri`（内存 UB 检测） | `--kani`（形式化模型检测） |
|---|---|---|---|
| **Windows (x86-64 / ARM64)** | 原生完整支持 | 原生支持（`+nightly miri`） | 通过 WSL2 |
| **macOS (Apple Silicon / Intel)** | 原生完整支持 | 原生支持（`+nightly miri`） | 原生支持 |
| **Linux (x86-64 / ARM64)** | 原生完整支持 | 原生支持（`+nightly miri`） | 原生支持 |

---

## 仓库结构

```text
rust-rattle-reins/
├── Cargo.toml                         # Workspace 配置 + 不可绕过的 `forbid` 死锁规则
├── .cargo/config.toml                 # 跨平台命令别名 `cargo reins`
├── AGENTS.md                          # 通用 AI 编程约束说明（Antigravity / Cursor / Codex 等）
├── CLAUDE.md                          # 指向 `@AGENTS.md`（沿用 anthropics/rattle 习惯）
├── NOTICE                             # 上游来源与 Apache-2.0 致谢声明
├── skills/
│   └── rust-rattle-reins/
│       ├── SKILL.md                   # 标准 Agent Skill，可直接装入 AI 编程工具
│       └── references/
│           ├── workflow.md            # 从极简 Spec 到高性能受控 Rust 的优化流程
│           └── lint-cheatsheet.md     # 每条 `forbid` 规则的地道修复速查表
├── crates/
│   ├── reins-contracts/               # 零依赖 `#![no_std]` 契约宏（`requires!`、`ensures!`、`invariant!`、`NonEmptySlice`、`BoundedUsize`）
│   └── reins-demo/                    # 完整示范模块：
│       ├── src/spec_oracle.rs         #   受保护的 Plain Oracle（人类几分钟即可审完的极简规范）
│       ├── src/fast_codec.rs          #   零 panic、零裸索引的高性能编解码器（启发式与校验器解耦）
│       ├── src/typestate.rs           #   编译期 Typestate 状态机与类线性资源协议
│       ├── tests/spec_equivalence.rs  #   受保护的差分等价与随机模糊对拍测试
│       └── tests/kani_proofs.rs       #   可选的 `#[cfg(kani)]` 形式化证明 harness
└── xtask/                             # 零依赖跨平台纯 Rust 监工命令行（`cargo reins`）
```

---

## 快速上手

环境要求：Rust **1.85+**（默认 `rustup` 安装自带 `clippy` 与 `rustfmt`）。

```sh
# 运行完整 AI 监管验证流水线（Windows / macOS / Linux 通用）
cargo reins verify

# 仅运行防作弊源码审计与受保护文件篡改检测
cargo reins audit

# 附加深度验证（如已安装对应工具）
cargo reins verify --miri
cargo reins verify --kani

# 当人类主动修改 Cargo.toml 规则或 spec_*.rs 规范文件时显式放行：
cargo reins verify --allow-spec-edit
```

---

## 四道“缰绳”如何管死 AI 生成的代码？

1. **编译器级绝对死锁（`forbid`，而非 `deny`）**：
   根目录 `Cargo.toml` 的 `[workspace.lints]` 将 `unsafe_code`、`unused_must_use`、`unwrap_used`、`expect_used`、`panic`、`todo`、`unimplemented`、`dbg_macro`、`indexing_slicing`、`arithmetic_side_effects`、`cast_possible_truncation`、`cast_sign_loss`、`cast_possible_wrap`、`float_cmp` 全部设为 **`forbid`**。AI 就算想在代码里偷偷加 `#[allow(...)]`，编译器会直接拒绝编译！
2. **防作弊与防偷改规范监工（`cargo reins`）**：
   - 扫描 `crates/**/*.rs`，拦截 `#[allow]`、`#[ignore]`、`todo!`、`unimplemented!`、`dbg!` 等绕过手段；
   - 检查 `git status`，如果 AI 未经允许擅自修改了 `Cargo.toml`、`crates/reins-contracts/`、`xtask/` 或任何受保护的规范文件（`**/spec_*.rs`），直接红灯拒收。
3. **Plain Oracle + 启发式/校验器解耦（`crates/reins-demo`）**：
   - `spec_oracle.rs` 提供极简、显然正确的参考解码器；
   - `fast_codec.rs` 借鉴 `anthropics/rattle/examples/zlib` 的设计，把高速哈希匹配启发式（`HashWindowHeuristic`）与极窄的字节校验写入器（`ValidatedEmitter`）彻底分离——AI 再怎么激进优化启发式搜索，也绝对破坏不了输出正确性；
   - `tests/spec_equivalence.rs` 运行 6,000+ 组确定性往返与恶意畸形流对拍测试，验证 `decode_fast` 与 `decode_oracle` 在正常和异常路径上逐字节完全一致。
4. **跨工具链可执行契约（`reins-contracts`）**：
   - `requires!`、`ensures!`、`invariant!` 在开发/测试期自动断言检查，在 Release 构建中零开销，在具备 AWS Kani 的环境（Linux / macOS / WSL2）中自动降级为 `kani::assume` / `kani::assert` 进行数学穷举证明。

---

## 配合 AI 编程工具使用

将你的 AI 编程工具（Antigravity、Claude Code、Cursor、Codex 等）指向本仓库即可：
- 工具会自动读取 [AGENTS.md](AGENTS.md) / [CLAUDE.md](CLAUDE.md)；
- 可直接将 [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) 作为 Agent Skill 加载；
- 要求 AI 每次完成改动后必须跑通 `cargo reins verify` 且返回码为 `0`。

---

## 来源注明与致谢

本项目是一个独立的标准 Rust 工程实践框架，其核心思想与文档/验证架构深受以下上游项目启发：

- **[anthropics/rattle](https://github.com/anthropics/rattle)**（Copyright 2026 Anthropic PBC，Apache-2.0 协议）：
  - 面向“不可信/可能偷懒的代码生成者”的威胁模型与监管思路（参见 `rattle/docs/THREAT_MODEL.md`）；
  - “Plain 参考实现 + 高速优化实现”以及“未验证启发式 + 窄校验提交层”的架构模式（参见 `rattle/examples/zlib`、`rattle/examples/ray_tracer`、`skills/rattle/references/large.md`）；
  - 将裸索引、隐式溢出、非法状态前移到编译期暴露的设计理念（参见 `rattle/docs/GUIDE.md`）；
  - AI 协作文档与 Agent Skills 组织方式（参见 `AGENTS.md`、`CLAUDE.md`、`skills/`）。

完整声明见 [NOTICE](NOTICE)。本项目不包含任何从 `anthropics/rattle` 复制的源代码，且与 Anthropic PBC 无隶属或背书关系。

## 开源协议

基于 [Apache License 2.0](LICENSE) 发布。
