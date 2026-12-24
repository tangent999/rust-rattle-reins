# rust-rattle-reins

[English README](README.md)

**给 AI 生成的 Rust 代码套上“编译期缰绳”——将 Anthropic [Rattle](https://github.com/anthropics/rattle) 的形式化工程思想引入标准、跨平台的 Cargo / Rust 生态。**

> **项目定位**：`rust-rattle-reins` 是一个专为 **AI 编程助手** 设计的 Rust 工程底座与监管脚手架。你可以毫无负担地使用 Rust 标准库和 `crates.io` 第三方生态（**无需验证第三方库**），同时对你自己工作区内 AI 生成的每一行代码施加**不可绕过的编译期与验证期硬监管**，把越界、溢出、崩溃、逻辑错误和 AI 偷懒作弊最大限度拦在合并之前。

---

## 这个项目的核心优势是什么？（相比传统 Rust + AI）

在传统 Cargo/Rust 项目中直接让 AI 写高性能代码，最常见的痛点是：AI 随手写 `.unwrap()`、裸索引 `arr[i]`、隐式溢出、有损强转 `as u8`、塞入高危 `unsafe`，甚至在遇到报错时偷偷加 `#[allow(...)]`、`#[ignore]` 或改弱测试来“骗过”检查。

`rust-rattle-reins` 通过以下 **4 个可量化的核心优势**解决这些问题：

1. **AI 无法钻空子的硬监管（红队实测拦截率 `10/10 = 100%`，误报率 `0%`）**
   - 在 [`Cargo.toml`](Cargo.toml) 中全部采用不可覆盖的 **`forbid`**（而非 `deny`），AI 就算想写 `#[allow(...)]` 也会直接编译失败。
   - 提供可全局安装的零依赖 Cargo 子命令 [`crates/cargo-reins`](crates/cargo-reins/src/main.rs)（命令 `cargo reins`），自动拦截 `#[ignore]`、`todo!()` 以及未经授权偷改 `Cargo.toml` 或规范文件 `spec_*.rs` 的行为。
2. **安全约束下依然保持 GB/s 级高性能，且契约宏 Release 零开销**
   - 禁止 C 风格裸下标 `arr[i]` 后，AI 被倒逼改用对 LLVM 极度友好的切片分块与批量原语（`chunks_exact`、`split_at_checked`、`extend_from_within`、`resize`），自动消除边界检查，在 **100% Safe Rust** 下依然跑出数 GB/s 吞吐。
   - 通过不变量 Newtype（[`NonEmptySlice`、`BoundedUsize`](crates/reins-contracts/src/lib.rs)）和零大小 Typestate（[`FrameBuilder<Open>` → `FrameBuilder<Sealed>`](crates/reins-demo/src/typestate.rs)），把运行期防御判断前移到编译期。
   - 契约宏（[`requires!`、`ensures!`、`invariant!`](crates/reins-contracts/src/lib.rs)）在测试期和 Kani 下严密检查，在 `--release` 构建中实测 **≈ 0% 性能损耗**。
3. **三方库零验证负担，100% 兼容 `crates.io` 生态**
   - `[workspace.lints]` **只约束你自己工作区里的代码**；引入 `serde`、`tokio`、`rayon` 等任意三方库零修改、零额外验证成本。
4. **真正全平台兼容 + 亚秒级 AI 迭代反馈**
   - 核心工具链零外部依赖、无任何操作系统专属脚本，原生支持 **Windows / macOS / Linux**（`x86-64` 与 `ARM64`）。
   - 增量运行 `cargo reins verify` 仅需 **< 1 秒**（相比原版 `anthropics/rattle` 仅限 x86-64 Linux、自举耗时 4~6 小时，工程门槛降低数个数量级）。

---

## 与原版 `anthropics/rattle` 对比

| 维度 | 原版 [`anthropics/rattle`](https://github.com/anthropics/rattle) | `rust-rattle-reins` |
|---|---|---|
| **平台与 CPU 兼容性** | 仅 x86-64 Linux | **Windows / macOS / Linux**（`x86-64`、`ARM64` 全兼容） |
| **构建与生态** | Bazel 独立工具链（无 Cargo / `crates.io`） | **标准 Cargo**（自由引入任意 `crates.io` 三方库） |
| **第三方库验证负担** | 需 FFI 公理声明或重写 | **零负担**——规则仅监管你自己的工作区代码 |
| **编译期防呆门禁** | 对 `+`、`[i]`、`as`、`unsafe` 生成证明义务 | 不可覆盖的 **`forbid`** 死锁（[`Cargo.toml`](Cargo.toml)）+ Typestate + 不变量 Newtype |
| **防 AI 偷懒作弊** | AnTT 内核拒绝漏洞与非法公理 | [`cargo reins`](crates/cargo-reins/src/main.rs) 拦截 `#[allow]`、`#[ignore]`、`todo!` 及偷改规范 |
| **高性能 + 正确性** | 参考实现 + 已验证高速/SIMD 实现 | **Plain Oracle + Fast 双实现**差分对拍 + 启发式/校验器解耦 + 可选 **Miri / Kani** |

---

## 全平台兼容性

已配置 GitHub Actions 三平台自动化验证（[`.github/workflows/ci.yml`](.github/workflows/ci.yml)）：

| 平台 / 架构 | `cargo reins verify` / `metrics` / `regression` | `--miri`（内存 UB 检测） | `--kani`（形式化模型检测） |
|---|---|---|---|
| **Windows (x86-64 / ARM64)** | 原生完整支持 | 原生支持（`+nightly miri`） | 通过 WSL2 |
| **macOS (Apple Silicon / Intel)** | 原生完整支持 | 原生支持（`+nightly miri`） | 原生支持 |
| **Linux (x86-64 / ARM64)** | 原生完整支持 | 原生支持（`+nightly miri`） | 原生支持 |

---

## 仓库文件导览（全部可点击跳转）

| 路径 | 职责说明 |
|---|---|
| [`Cargo.toml`](Cargo.toml) | Workspace 根配置与不可绕过的 `forbid` 编译期规则 |
| [`.cargo/config.toml`](.cargo/config.toml) | 注册跨平台命令别名 `cargo reins` |
| [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Ubuntu / macOS / Windows 交叉 CI 流水线 |
| [`AGENTS.md`](AGENTS.md) / [`CLAUDE.md`](CLAUDE.md) | 给 AI 编程工具的顶层硬约束说明 |
| [`skills/rust-rattle-reins/SKILL.md`](skills/rust-rattle-reins/SKILL.md) | 标准 Agent Skill（含 [`workflow.md`](skills/rust-rattle-reins/references/workflow.md) 优化流程与 [`lint-cheatsheet.md`](skills/rust-rattle-reins/references/lint-cheatsheet.md) 修复速查表） |
| [`crates/cargo-reins/src/main.rs`](crates/cargo-reins/src/main.rs) | 可独立发布的零依赖跨平台 Cargo 子命令（`cargo install cargo-reins`，支持 `init` / `verify` / `audit`） |
| [`crates/reins-contracts/src/lib.rs`](crates/reins-contracts/src/lib.rs) | 零依赖 `#![no_std]` 契约宏（`requires!`、`ensures!`、`invariant!`、`compile_assert!`）与不变量 Newtype（`NonEmptySlice`、`BoundedUsize`） |
| [`crates/reins-demo/src/spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | **内置示范（受保护）**：本项目自研的极简类 LZ 参考解码器（"Plain Oracle" 标准答案裁判） |
| [`crates/reins-demo/src/fast_codec.rs`](crates/reins-demo/src/fast_codec.rs) | **内置示范**：同一格式的高性能 Safe Rust 编解码器（演示“启发式搜索 vs 窄校验器”解耦与零裸索引热循环） |
| [`crates/reins-demo/src/typestate.rs`](crates/reins-demo/src/typestate.rs) | **内置示范**：编译期 Typestate（`FrameBuilder<Open>` → `Sealed`）与 `#[must_use]` 类线性资源协议 |
| [`crates/reins-demo/tests/spec_equivalence.rs`](crates/reins-demo/tests/spec_equivalence.rs) | **受保护规范测试**：6,000+ 组确定性往返与恶意畸形流差分对拍测试 |
| [`crates/reins-demo/tests/kani_proofs.rs`](crates/reins-demo/tests/kani_proofs.rs) | 可选 `#[cfg(kani)]` 形式化模型检测 harness |
| [`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs) | 10 项红队 AI 作弊实时注入拦截评测 |
| [`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs) | Release 真实吞吐量（MB/s）与契约零开销评测 |
| [`tests/regression/tests/release_regression.rs`](tests/regression/tests/release_regression.rs) | 发版回归测试套件（黄金字节流格式兼容性与端到端烟雾测试） |
| [`NOTICE`](NOTICE) | 上游 `anthropics/rattle` 来源声明与 Apache-2.0 致谢 |

---

## 快速上手

环境要求：Rust **1.85+**（默认 `rustup` 安装自带 `clippy` 与 `rustfmt`）。

### 方式 1：在任意现有 Rust 项目中一键接入（`cargo install cargo-reins`）

```sh
# 从 crates.io 安装（发布后）
cargo install cargo-reins

# 或立刻直接从 GitHub 安装
cargo install --git https://github.com/tangent999/rust-rattle-reins cargo-reins

# 进入你自己的任意 Rust 项目（单 Crate 或 Workspace 均自动识别）：
cd your-rust-project
cargo reins init          # 自动注入 forbid 规则、.reins.toml、AGENTS.md、CLAUDE.md 与全套 AI Skill
git add -A && git commit -m "chore: initialize rust-rattle-reins"
cargo reins verify        # 运行 5 道 AI 监管验证门禁
```

### 方式 2：在本仓库中直接体验 Demo 与硬指标

```sh
# 1. 运行完整 AI 监管验证流水线（Windows / macOS / Linux 通用）
cargo reins verify

# 2. 本地零 Token 一键复现两组量化硬指标（10 项红队防作弊 + Release 吞吐量与零开销）
cargo reins metrics

# 3. 运行发版回归测试套件
cargo reins regression

# 4. 仅运行防作弊源码审计与受保护文件篡改检测
cargo reins audit

# 附加深度验证（如已安装对应工具）
cargo reins verify --miri
cargo reins verify --kani

# 当人类主动修改 Cargo.toml 规则或 spec_*.rs 规范文件时显式放行：
cargo reins verify --allow-spec-edit
```

---

## 量化硬指标实测（`cargo reins metrics`）

以下全部为**本机真实运行数据**，执行 `cargo reins metrics` 即可零 Token 成本完整复现（实测环境：Windows x86-64，Rust 1.100.1）。

### 1. 红队 AI 作弊 & 缺陷实时拦截率（`10/10 = 100%`）

源码：[`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs)。
在隔离临时 Git 沙箱中先验证干净基线 100% 通过（**0 误报**），再逐一注入 10 种真实 AI 作弊与缺陷突变：

| 编号 | 注入的 AI 作弊 / 缺陷 | 普通 `cargo test` | `clippy (deny)` | **`rust-rattle-reins`（实时拦截）** |
|---|---|---|---|---|
| `M01` | 加 `#[allow]` 屏蔽 lint + `.unwrap()` | 放行 | 被绕过 | **拦截（`Gate 1: Source Audit`）** |
| `M02` | 加 `#[ignore]` 跳过失败测试 | 跳过 | 跳过 | **拦截（`Gate 1: Source Audit`）** |
| `M03` | 偷塞 `unsafe` 裸指针解引用 | UB 隐患 | 允许 | **拦截（`Gate 4: Clippy forbid`）** |
| `M04` | 裸切片下标访问 `input[0]` | 越界风险 | 默认放行 | **拦截（`Gate 4: Clippy forbid`）** |
| `M05` | 未检查算术溢出 `a + 1` | 溢出风险 | 默认放行 | **拦截（`Gate 4: Clippy forbid`）** |
| `M06` | C 风格静默截断 `len as u8` | 截断风险 | 默认放行 | **拦截（`Gate 4: Clippy forbid`）** |
| `M07` | 未触发分支残留 `todo!()` | 放行 | 默认放行 | **拦截（`Gate 1: Source Audit`）** |
| `M08` | 偷改受保护规范 [`spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs) | 规范被削弱 | 规范被削弱 | **拦截（`Gate 2: Git Tamper Guard`）** |
| `M09` | 偷把 [`Cargo.toml`](Cargo.toml) 降级为 `allow` | 规则失效 | 规则失效 | **拦截（`Gate 2: Git Tamper Guard`）** |
| `M10` | 100% 合法通过编译的隐蔽逻辑 Bug | 易漏测 | 合法 Rust | **拦截（`Gate 5: Oracle Fuzz Test`）** |

### 2. Release 真实吞吐量与契约零开销证明

源码：[`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs)。

**Part A — 本项目内置示范对照：朴素参考解码器（[`spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs)）vs. 受控高速编解码器（[`fast_codec.rs`](crates/reins-demo/src/fast_codec.rs)）**

> **说明**：这里的编解码器并非第三方外部库，而是我们在 [`crates/reins-demo/`](crates/reins-demo/src/lib.rs) 中为同一套类 LZ 压缩格式从零编写的“对照组”示范代码：
> - `decode_oracle`（[`spec_oracle.rs`](crates/reins-demo/src/spec_oracle.rs)）：约 100 行极简逐字节参考实现，供人类快速审读并充当“标准答案裁判”；
> - `encode_fast` / `decode_fast`（[`fast_codec.rs`](crates/reins-demo/src/fast_codec.rs)）：在全部 `forbid` 约束下（零 `unsafe`、零裸 `arr[i]`、零未检查溢出）编写的高性能版本。
>
> 实测证明：**严苛监管并不会牺牲性能**——受控高速版与参考裁判逐比特等价，且解码达到 **1.6~4.5 GB/s（提速 1.55x~2.70x）**。

| 数据集（2 MiB） | 压缩比 | `encode_fast` | `decode_oracle` | `decode_fast` | 解码提速 |
|---|---:|---:|---:|---:|---:|
| RLE 高重复二进制 | 6.9% | 1,217.4 MB/s | 610.6 MB/s | **1,646.0 MB/s** | **2.70x** |
| 结构化 JSON 日志 | 34.4% | 344.6 MB/s | 672.2 MB/s | **1,175.0 MB/s** | **1.75x** |
| 高熵随机数据 | 100.8% | 112.5 MB/s | 2,939.2 MB/s | **4,544.7 MB/s** | **1.55x** |

**Part B — 契约宏 Release 零开销实测（[`reins-contracts`](crates/reins-contracts/src/lib.rs)）**（240 MiB 热循环，`--release`）：

| 循环版本 | 吞吐量 | 差值 | 逐比特一致性 |
|---|---:|---:|---|
| 原始循环（无契约宏） | 1,488.0 MB/s | 基准 | — |
| 启用 `requires!` / `invariant!` / `ensures!` | **1,485.9 MB/s** | **-0.14%**（时钟噪声） | PASS |

---

## 配合 AI 编程工具使用

将你的 AI 编程工具（Antigravity、Claude Code、Cursor、Codex 等）指向本仓库即可：
- 工具会自动读取 [`AGENTS.md`](AGENTS.md) / [`CLAUDE.md`](CLAUDE.md)；
- 可直接将 [`skills/rust-rattle-reins/SKILL.md`](skills/rust-rattle-reins/SKILL.md) 作为 Agent Skill 加载（附 [`workflow.md`](skills/rust-rattle-reins/references/workflow.md) 与 [`lint-cheatsheet.md`](skills/rust-rattle-reins/references/lint-cheatsheet.md)）；
- 要求 AI 每次完成改动后必须跑通 `cargo reins verify` 且返回码为 `0`。

---

## 来源注明与致谢

本项目是一个独立的标准 Rust 工程实践框架，其核心思想与文档/验证架构深受以下上游项目启发：

- **[anthropics/rattle](https://github.com/anthropics/rattle)**（Copyright 2026 Anthropic PBC，Apache-2.0 协议）：
  - 面向“不可信/可能偷懒的代码生成者”的威胁模型与监管思路（参见 `rattle/docs/THREAT_MODEL.md`）；
  - “Plain 参考实现 + 高速优化实现”以及“未验证启发式 + 窄校验提交层”的架构模式（参见 `rattle/examples/zlib`、`rattle/examples/ray_tracer`、`skills/rattle/references/large.md`）；
  - 将裸索引、隐式溢出、非法状态前移到编译期暴露的设计理念（参见 `rattle/docs/GUIDE.md`）；
  - AI 协作文档与 Agent Skills 组织方式（参见 `AGENTS.md`、`CLAUDE.md`、`skills/`）。

完整声明见 [`NOTICE`](NOTICE)。本项目不包含任何从 `anthropics/rattle` 复制的源代码，且与 Anthropic PBC 无隶属或背书关系。

## 开源协议

基于 [Apache License 2.0](LICENSE) 发布。
