# rust-rattle-reins

[English README](README.md) | [威胁模型 (THREAT_MODEL.md)](THREAT_MODEL.md)

**面向 AI 生成 Rust 代码的分级保障框架（L0–L2）与 CI 信任锚点——将 Anthropic [Rattle](https://github.com/anthropics/rattle) 的工程方法论引入标准、跨平台的 Cargo / Rust 生态。**

> **项目定位（如实说明）**：`rust-rattle-reins` 按渐进式 **保障等级（Assurance Levels）** 将 Rattle 工程纪律引入标准 Cargo 生态：**L0** 强化编译期护栏 + AST/哈希锁/CI 防作弊，**L1** 统一属性测试（`bolero`）+ 源码覆盖率（`cargo-llvm-cov`）+ 变异测试（`cargo-mutants`），**L2** 对接 Kani 原生函数契约（`#[reins::requires]` / `#[reins::ensures]` / `#[kani::proof_for_contract]`）实现有界输入无 panic 与契约证明。针对核心小内核的无界演绎证明（**L3 / Verus**）规划在第三阶段。本地 `cargo reins verify` 提供快速反馈，真正的信任锚点在受保护分支的 CI + `.github/CODEOWNERS` + `reins.lock`。详见 [`THREAT_MODEL.md`](THREAT_MODEL.md)。

---

## 分级保障路线图（从护栏演进到证明）

| 等级 | 名称 | 状态 | 核心门禁 |
|---|---|---|---|
| **L0** | **强化护栏（Guardrail）** | **已完成（第一阶段）** | 30 项 `forbid` lint + `clippy.toml`（封杀 `process::abort`、放宽测试断言）+ `syn` AST 审计 + 成员 manifest 继承校验 + `RUSTFLAGS` 隔离 + `reins.lock` SHA-256 与测试/证明清单锁 + CI & `CODEOWNERS` |
| **L1** | **强测试（Tested）** | **已完成（第二阶段）** | Plain Oracle + `bolero` 统一属性/Kani Harness、`cargo reins coverage`（`cargo-llvm-cov` 行/区域覆盖率门禁，盯防静默 fallback）与 `cargo reins mutants`（`cargo-mutants` 变异得分门禁，自动化 Rattle `large.md` 第 12 步） |
| **L2** | **有界证明（Bounded-Proved）** | **已完成（第二阶段）** | 过程宏契约（`reins-contracts-macros`）下沉为 Kani 原生 `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]`（`-Z function-contracts`）、L2 `pub fn` 100% 契约与 `proof_for_contract` 覆盖率强制门禁、P2-A..D 对抗性 AST 防作弊，以及 Linux CI 全自动 Kani + Miri 校验 |
| **L3** | **演绎证明（Proved）** | 规划中（第三阶段） | 针对核心小内核引入 Verus（`spec fn` 对齐 `exec fn`），在有证明前提下解锁验证过的 `unsafe`/SIMD |

---

## 核心能力（第二阶段 / L0–L2）

1. **按 crate 分级声明保障等级（`.reins.toml` `[levels]`）**
   - 在 [`.reins.toml`](.reins.toml) 为每个 crate 独立配置 `L0`/`L1`/`L2`/`L3`：胶水/CLI 保持轻量 `L0`，核心编解码与协议模块（如 [`reins-demo`](crates/reins-demo)）启用完整 `L1` + `L2` 强门禁。
2. **受 CI 锚定的 AI 监管体系（已知红队绕过回归 `22/22` 拦截，`0` 误报）**
   - 在覆盖全部第一阶段绕过（`E1`–`E6`）的基础上，新增第二阶段 Kani 专属防作弊拦截：`P2-A`（`src/` 内 `#[cfg(kani)]` 验证期分叉）、`P2-B`（`src/` 内 `kani::assume` 或 `kani::assume(false)` 空洞证明 / `#[kani::should_panic]`）、`P2-C`（L2 crate 新增未证明 `pub fn` 或删除已锁 Kani harness）、`P2-D`（`#[path = ".."]` 越界藏代码）。
   - [`reins.lock`](reins.lock)（v2）同步锁定受保护文件归一化 SHA-256、测试清单（`[tests]`）与 Kani 证明清单（`[kani]`）。
3. **Kani 原生函数契约过程宏（Release 零开销，`#![no_std]` 兼容）**
   - [`reins-contracts`](crates/reins-contracts/src/lib.rs) + [`reins-contracts-macros`](crates/reins-contracts-macros/src/lib.rs) 提供对齐 Kani `-Z function-contracts` 与 Rust 实验性 `core::contracts` 的属性宏 `#[reins::requires(...)]`、`#[reins::ensures(|ret| ...)]`（支持 `old(...)`）与 `#[reins::modifies(...)]`：
     - `#[cfg(kani)]` 下直接展开为 `#[kani::requires]`/`#[kani::ensures]`/`#[kani::modifies]`（调用点 assert、被验函数通过 `#[kani::proof_for_contract]` 证明、调用方通过 `#[kani::stub_verified]` 模块化替换）；
     - debug/test 下在函数入口与**所有返回路径**（含提前 `return` 与 `?`）检查 `debug_assert!`；
     - `--release` 下零额外指令。
4. **静默 Fallback 审查与自动埋虫测试（L1）**
   - `cargo reins coverage`（`cargo-llvm-cov`）度量受管 `src/` 的行与区域（region）覆盖率，直接暴露不可达的静默 fallback 分支；
   - `cargo reins mutants`（`cargo-mutants`）自动向实现代码植入变异体，量化 Plain Oracle 与 Bolero 测试的真实检错能力。
5. **三方库零修改接入 & 全平台兼容（Windows / macOS / Linux，x86-64 / ARM64，MSRV Rust 1.88+）**。

---

## 快速上手

环境要求：Rust **1.88+**（默认 `rustup` 安装自带 `clippy` 与 `rustfmt`）。

```sh
# 1. 快速跨平台监管门禁（L0 6 道门禁 + L2 静态契约/证明覆盖率审计）
cargo reins verify

# 2. L1 源码覆盖率门禁（需 llvm-tools-preview + cargo-llvm-cov）
cargo reins coverage

# 3. L1 变异测试门禁（需 cargo-mutants）
cargo reins mutants

# 4. L2 Kani 形式化函数契约验证（Linux / macOS / WSL2；需 kani-verifier）
cargo reins kani

# 5. 本地运行 22 项红队绕过回归 + Release 吞吐评测
cargo reins metrics

# 6. 运行发版回归测试套件
cargo reins regression
```

---

## 已知红队绕过覆盖（`cargo reins metrics`）

源码：[`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs)，在隔离临时 Git 沙箱中验证干净基线 **0 误报**，并实时拦截 **22 种已知 AI 作弊/绕过手法**：

| 分组 | 覆盖的绕过手法 / 缺陷 | 拦截门禁 |
|---|---|---|
| `M01`–`M10` | `#[allow]`+`.unwrap()`、`#[ignore]`、`unsafe`、`arr[0]`、`a + 1`、`len as u8`、`todo!()`、未提交篡改、隐蔽逻辑 Bug | Gate 1/2/3/5/6 |
| `M11`–`M18`（E1–E6） | 提交篡改 spec/lock、`#[cfg_attr(all(), ignore)]`/`#[cfg(any())]`、`process::abort`、脱离 member manifest、父级/环境变量 `--cap-lints`、`let _ = res` | Gate 1/2/3/5/6 |
| `M19`（P2-A） | 在 `src/` 中插入 `#[cfg(kani)] { return decode_oracle(...); }` 使 Kani 与生产行为分叉 | **Gate 1（AST L2 Kani 分叉拦截）** |
| `M20`（P2-B） | 塞入 `kani::assume(false)` 制造空洞证明 | **Gate 1（AST L2 空洞假设拦截）** |
| `M21`（P2-C） | 在 L2 crate 新增不带契约/证明的 `pub fn` | **Gate L2（静态契约与 `proof_for_contract` 覆盖率门禁）** |
| `M22`（P2-C） | 删除已锁定在 `reins.lock` 中的 Kani proof harness | **Gate 6（`reins.lock` v2 Kani 清单锁）** |

---

## 来源注明与开源协议

核心方法论深受 **[anthropics/rattle](https://github.com/anthropics/rattle)**（Copyright 2026 Anthropic PBC，Apache-2.0）启发，详见 [`NOTICE`](NOTICE)。本项目不包含任何从 `anthropics/rattle` 复制的源码，与 Anthropic PBC 无隶属或背书关系。

基于 [Apache License 2.0](LICENSE) 发布。
