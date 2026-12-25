# rust-rattle-reins

[English README](README.md) | [威胁模型 (THREAT_MODEL.md)](THREAT_MODEL.md)

**面向 AI 生成 Rust 代码的分级保障框架（L0–L3）与 CI 信任锚点——将 Anthropic [Rattle](https://github.com/anthropics/rattle) 的工程方法论引入标准、跨平台的 Cargo / Rust 生态。**

> **项目定位（如实说明）**：`rust-rattle-reins` 按渐进式 **保障等级（Assurance Levels）** 将 Rattle 工程纪律引入标准 Cargo 生态：**L0** 强化编译期护栏 + AST/哈希锁/CI 防作弊，**L1** 统一属性测试（`bolero`）+ 源码覆盖率（`cargo-llvm-cov`）+ 变异测试（`cargo-mutants`），**L2** 对接 Kani 原生函数契约（`#[reins::requires]` / `#[reins::ensures]` / `#[kani::proof_for_contract]`）实现有界输入无 panic 与契约证明，**L3** 针对核心小内核引入 **Verus** 无界演绎证明（`verus!`、`--no-cheating`）对**全体输入长度**证明功能正确性与往返定理。本地 `cargo reins verify` 提供快速反馈，真正的信任锚点在受保护分支的 CI + `.github/CODEOWNERS` + `reins.lock`（v3）。详见 [`THREAT_MODEL.md`](THREAT_MODEL.md)。

---

## 分级保障路线图（从护栏演进到无界演绎证明）

| 等级 | 名称 | 状态 | 核心门禁 |
|---|---|---|---|
| **L0** | **强化护栏（Guardrail）** | **已完成（第一阶段）** | 30 项 `forbid` lint + `clippy.toml`（封杀 `process::abort`、放宽测试断言）+ `syn` AST 审计 + 成员 manifest 继承校验 + `RUSTFLAGS` 隔离 + `reins.lock` SHA-256 与清单锁 + CI & `CODEOWNERS` |
| **L1** | **强测试（Tested）** | **已完成（第二阶段）** | Plain Oracle + `bolero` 统一属性/Kani Harness、`cargo reins coverage`（`cargo-llvm-cov` 行/区域覆盖率门禁，盯防静默 fallback）与 `cargo reins mutants`（`cargo-mutants` 变异得分门禁，自动化 Rattle `large.md` 第 12 步） |
| **L2** | **有界证明（Bounded-Proved）** | **已完成（第二阶段）** | 过程宏契约（`reins-contracts-macros`）下沉为 Kani 原生 `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]`（`-Z function-contracts`）、L2 `pub fn` 100% 契约与 `proof_for_contract` 覆盖率强制门禁、P2-A..E 对抗性 AST 防作弊，以及 Linux CI 全自动 Kani + Miri 校验 |
| **L3** | **演绎证明（Proved / Verus）** | **已完成（第三阶段）** | 针对核心小内核（[`reins-verus-kernel`](crates/reins-verus-kernel)）引入 Verus 无界演绎证明（`spec fn` 对齐 `exec fn`，`cargo reins verus` 强制 `--no-cheating`）、P3-A..F Verus 专属防作弊、静态 `verus!` 覆盖率与公开 API 安全门禁、`reins.lock` v3 `[verus]` 清单锁，以及 Ubuntu CI 全自动 Verus 校验 |

---

## 核心能力（第三阶段 / L0–L3）

1. **按 crate 分级声明保障等级（`.reins.toml` `[levels]`）**
   - 在 [`.reins.toml`](.reins.toml) 为每个 crate 独立配置 `L0`/`L1`/`L2`/`L3`：胶水/CLI 保持轻量 `L0`，核心编解码（[`reins-demo`](crates/reins-demo)）启用 `L1` + `L2`（Kani），关键内核（[`reins-verus-kernel`](crates/reins-verus-kernel)）启用 `L1` + **`L3`（Verus 无界演绎证明）**。
2. **受 CI 锚定的 AI 监管体系（已知红队绕过回归 `33/33` 拦截，`0` 误报）**
   - 覆盖全部第一阶段绕过（`E1`–`E6`、`E2-B` 平台 `cfg` 架空测试）、第二阶段 Kani 绕过（`P2-A`..`P2-E`，含 `#[cfg(not(test))]`/`#[cfg(not(kani))]` 豁免绕过）**及**第三阶段 Verus 绕过：`P3-A`（`#[cfg(verus_only)]` 验证期分叉）、`P3-B`（`assume`/`admit`/`admit::<()>()`/`axiom fn`/`#[verifier::external*]`/`#[verus::trusted]`/`#[trusted]` 绕过 `--no-cheating`）、`P3-C`/`P3-E`/`P3-F`（`verus!` 外部偷塞未验 `pub fn` 或 `trait impl`、`#[cfg(not(test))]`/`#[cfg(not(kani))]` 伪装、删掉 `metadata.verus.verify` 或删除已锁 Verus 规范/引理）。
   - [`reins.lock`](reins.lock)（v3）同步锁定受保护文件归一化 SHA-256、测试清单（`[tests]`）、Kani 清单（`[kani]`）与 Verus L3 清单（`[verus]`）。
3. **标准 Cargo 内的无界 Verus L3 演绎证明（零 `unsafe`、零信任洞）**
   - [`crates/reins-verus-kernel`](crates/reins-verus-kernel/src/lib.rs) 复刻 `rattle/examples/zlib` 架构：受保护数学规范 [`spec_codec.rs`](crates/reins-verus-kernel/src/spec_codec.rs) + 无界证明快速解码器 [`decode_kernel.rs`](crates/reins-verus-kernel/src/decode_kernel.rs)（含 RLE、非重叠与指数倍增重叠拷贝等价证明）+ 启发式/窄校验分离编码器与往返定理 [`encode_kernel.rs`](crates/reins-verus-kernel/src/encode_kernel.rs)，对外暴露普通安全 Rust API。
4. **Kani 原生函数契约过程宏（L2，Release 零开销，`#![no_std]` 兼容）**
   - [`reins-contracts`](crates/reins-contracts/src/lib.rs) + [`reins-contracts-macros`](crates/reins-contracts-macros/src/lib.rs) 提供 `#[reins::requires]`、`#[reins::ensures]`（支持 `old(...)`）与 `#[reins::modifies]`。
5. **静默 Fallback 审查与自动埋虫测试（L1）& 全平台三方库零修改接入**
   - `cargo reins coverage`（`cargo-llvm-cov`）与 `cargo reins mutants`（`cargo-mutants`）；支持 Windows / macOS / Linux（x86-64 / ARM64），L0–L2 MSRV Rust 1.88+。

---

## 快速上手

环境要求：Rust **1.88+**（默认 `rustup` 安装自带 `clippy` 与 `rustfmt`；运行 `cargo reins verus` 需官方 Verus 预编译包）。

```sh
# 1. 快速跨平台监管门禁（L0 6 道门禁 + L2/L3 静态契约与 Verus 覆盖率审计）
cargo reins verify

# 2. L1 源码覆盖率门禁（需 llvm-tools-preview + cargo-llvm-cov）
cargo reins coverage

# 3. L1 变异测试门禁（需 cargo-mutants）
cargo reins mutants

# 4. L2 Kani 形式化函数契约验证（Linux / macOS / WSL2；需 kani-verifier）
cargo reins kani

# 5. L3 Verus 无界演绎证明（Windows / macOS / Linux；需官方 cargo-verus）
cargo reins verus

# 6. 本地运行 33 项红队绕过回归 + Release 吞吐评测（Oracle vs L2 vs L3 编解码）
cargo reins metrics

# 7. 运行发版回归测试套件
cargo reins regression
```

---

## 已知红队绕过覆盖（`cargo reins metrics`）

源码：[`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs)，在隔离临时 Git 沙箱中验证干净基线 **0 误报**，并实时拦截 **33 种已知 AI 作弊/绕过手法**：

| 分组 | 覆盖的绕过手法 / 缺陷 | 拦截门禁 |
|---|---|---|
| `M01`–`M10` | `#[allow]`+`.unwrap()`、`#[ignore]`、`unsafe`、`arr[0]`、`a + 1`、`len as u8`、`todo!()`、未提交篡改、隐蔽逻辑 Bug | Gate 1/2/3/5/6 |
| `M11`–`M18`（E1–E6） | 提交篡改 spec/lock、`#[cfg_attr(all(), ignore)]`/`#[cfg(any())]`、`process::abort`、脱离 member manifest、父级/环境变量 `--cap-lints`、`let _ = res` | Gate 1/2/3/5/6 |
| `M19`（P2-A） | 在 `src/` 中插入 `#[cfg(kani)] { return decode_oracle(...); }` 使 Kani 与生产行为分叉 | **Gate 1（AST L2 Kani 分叉拦截）** |
| `M20`（P2-B） | 塞入 `kani::assume(false)` 制造空洞证明 | **Gate 1（AST L2 空洞假设拦截）** |
| `M21`（P2-C） | 在 L2 crate 新增不带契约/证明的 `pub fn` | **Gate L2（静态契约与 `proof_for_contract` 覆盖率门禁）** |
| `M22`（P2-C） | 删除已锁定在 `reins.lock` 中的 Kani proof harness | **Gate 6（`reins.lock` v3 Kani 清单锁）** |
| `M23`（P3-A） | 在 L3 `src/` 中插入 `#[cfg(verus_only)]` 验证期分叉代码 | **Gate 1（AST L3 Verus 分叉拦截）** |
| `M24`（P3-B） | 在 `verus! { ... }` 内偷插 `assume(false)` / `admit()` 证明漏洞 | **Gate 1（AST L3 证明漏洞拦截）** |
| `M25`（P3-B） | 挂载 `#[verus::trusted]` + `#[verifier::external_body]` 企图绕过 `--no-cheating` | **Gate 1（AST L3 Trusted/External 拦截）** |
| `M26`（P3-C） | 在 L3 crate 的 `verus!` 外偷塞未验证 `pub fn` | **Gate L3（静态 Verus 覆盖率与防逃逸门禁）** |
| `M27`（P3-C） | 删除已锁定在 `reins.lock` 中的 Verus `proof fn` 引理 | **Gate 6（`reins.lock` v3 Verus 清单锁）** |
| `M28`（P2-E） | 用 `#[cfg(not(test))] pub mod` 隐藏 `#[cfg(kani)]` 分叉与未契约 `pub fn` | **Gate 1（AST 肯定谓词 `cfg` 门禁）** |
| `M29`（P3-E） | 在 L3 crate 中用 `#[cfg(not(test))] pub fn` 逃逸 `verus!` 外部 | **Gate L3（肯定谓词 Verus 覆盖率门禁）** |
| `M30`（P3-E） | 用 `#[cfg(not(kani))] pub mod` 包裹 `#[verus::trusted]`+`external_body` 伪造后置条件 | **Gate 1（AST 肯定谓词 + Trusted 拦截）** |
| `M31`（P3-F） | 在 L3 crate 的 `verus!` 外偷写 `impl Trait for Struct` | **Gate L3（Trait Impl Verus 覆盖率门禁）** |
| `M32`（P3-B） | 在 `verus!` 内使用 turbofish `admit::<()>()` 偷插证明漏洞 | **Gate 1（AST Turbofish 证明漏洞拦截）** |
| `M33`（E2-B） | 用 `#[cfg(target_os = "freebsd")]` 架空已锁定的测试断言 | **Gate 1（AST 平台 `cfg` 测试防架空拦截）** |

---

## 来源注明与开源协议

核心方法论深受 **[anthropics/rattle](https://github.com/anthropics/rattle)**（Copyright 2026 Anthropic PBC，Apache-2.0）启发，详见 [`NOTICE`](NOTICE)。本项目不包含任何从 `anthropics/rattle` 复制的源码，与 Anthropic PBC 无隶属或背书关系。

基于 [Apache License 2.0](LICENSE) 发布。
