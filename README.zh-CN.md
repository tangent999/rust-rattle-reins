# rust-rattle-reins

## 0.5.0 · 性能实验与证明复用

查看[操作指南](docs/performance.zh-CN.md)。`bench` 记录原始样本和峰值内存。`explore` 在预算内筛选，再用保留输入和完整验收核对交付文件。`setup` 预览所需工具，`verify --fresh` 强制重新证明。

[English](README.md) · [威胁模型](THREAT_MODEL.md)

用一条命令验收 AI 编写的 Rust 代码。先从编译规则、源码审计和测试开始，需要更强保证时再给指定包增加覆盖率、变异测试、Kani 有界验证或 Verus 演绎证明。

## 0.4.0 验收规格和局部检查

默认输出英文。加 `--lang zh` 查看中文摘要。用 `cargo reins spec --lang zh` 阅读规格，用 `cargo reins spec --proposal candidate.toml --lang zh` 比较候选文件。先运行 `cargo reins init --module src/export --dry-run --lang zh` 预览，再用 `cargo reins inspect --module src/export --test-filter exports --caller ui --lang zh` 检查目标和调用方。局部结果不能代替正式验收。

[双语示例与升级说明](docs/acceptance.zh-CN.md) · [English](docs/acceptance.md)。JSON 第 2 版状态字段使用 `passed`、`failed`、`incomplete`、`diagnostic`。升级后重新验收。

## 用 Cargo 安装 0.5.0

准备本地 Git 仓库、Rust 1.88 或更高版本、Clippy 和 rustfmt。只用 L0 无需安装 Python、证明工具或配置 GitHub。请在自己的项目目录执行，Reins 源码仓库有指向开发版的 Cargo 别名。

```sh
cargo install cargo-reins --version 0.5.0 --locked
cargo reins --version
```

## 验证在哪个环境运行

运行 `cargo reins doctor --lang zh` 查看各步骤的执行环境和工具。Windows 上的 `verify` 通过 WSL 运行 Kani。Windows GNU 版还会通过 WSL 运行覆盖率和变异测试。MSVC 版在设置了 `REINS_WSL` 时也会把这两步交给 WSL。请在两边安装相同版本的 CLI，升级后重新运行 `verify`。

Linux 和 WSL 需要 util-linux 提供的 `/usr/bin/prlimit`。Reins 根据可用内存选择 1 至 3 个并发任务，给每个 Cargo 测试程序设置 512 至 2048 MiB 的虚拟地址空间上限，原版测试也适用。此限制不覆盖编译器、整个虚拟机和 Windows 原生测试。请使用 Linux 本机目标，不设置自定义运行器。Rust 内存分配失败不计入捕获数，超时沿用原评分规则。

测试中断或分配失败导致无法判定是否达标时，返回「未完成」（退出码 2）。确定得分低于要求时，返回「不通过」（退出码 1）。两种情况都不会交付。用 `cargo reins report --lang zh` 查看上次结果，打开报告中的 `mutants.log` 查看详情。已经完成的证明会保留，等待执行的交付样例在 JSON 中标记为 `pending`。

### 接入优化内核

0.3.1 首次在 crates.io 发布 [reins-verus-kernel](crates/reins-verus-kernel/README.md)。使用新编码器或批量二分查询时，在业务包里运行 `cargo add reins-verus-kernel@0.5.0` 并调用库接口。单独安装 CLI 不会改写已有业务代码。运行内核无需本地安装 Verus。

### 首次接入

先保存已有改动，在目标项目根目录预览。只选两个包时，给下面两条 init 命令都加上 `-p exporter -p geometry`，换成你自己的包名。

```sh
cargo reins init --dry-run
cargo reins init
cargo reins doctor
```

由人确认检查范围、等级和业务要求，再运行 `cargo reins lock`，审阅文件差异并把基线和项目文件提交到本地 Git。已有 0.2.x 项目请先读[迁移说明](docs/local.zh-CN.md)，不要重复初始化或直接覆盖原锁。

### 每次 AI 交付

```sh
cargo reins check
cargo reins verify
cargo reins report
```

开发中运行 `check`。交付前用 `verify` 自动执行 Release 测试、相应等级的覆盖率、变异测试、Kani 或 Verus，以及已配置的交付案例。`report` 复查最近一次结果和文件摘要。退出码 0 表示通过，1 表示不通过，2 表示未完成。查看结果时先看包名和等级。

[完整中文指南](docs/local.zh-CN.md) · [Agent 操作说明](skills/rust-rattle-reins/references/local-delivery.md) · [升级变化](CHANGELOG.md)

## 0.2.2 历史设计与实测数据

下列章节保留旧版设计及实测数据。0.3.0 的公开原语在 Release 下保留安全检查，已移除 `proved_unreachable`，具体消除了哪些检查需依据目标程序的机器码判断。

## 分级保障路线图（从护栏演进到无界演绎证明）

| 等级 | 名称 | 状态 | 核心门禁 |
|---|---|---|---|
| **L0** | **强化护栏（Guardrail）** | **已完成（第一阶段）** | 30 项 `forbid` lint + `clippy.toml`（封杀 `process::abort`、放宽测试断言）+ `syn` AST 审计 + 成员 manifest 继承校验 + `RUSTFLAGS` 隔离 + `reins.lock` SHA-256 与清单锁 + CI & `CODEOWNERS` |
| **L1** | **强测试（Tested）** | **已完成（第二阶段）** | Plain Oracle + `bolero` 统一属性/Kani Harness、`cargo reins coverage`（`cargo-llvm-cov` 行/区域覆盖率门禁，盯防静默 fallback）与 `cargo reins mutants`（`cargo-mutants` 变异得分门禁，自动化 Rattle `large.md` 第 12 步） |
| **L2** | **有界证明（Bounded-Proved）** | **已完成（第二阶段）** | 过程宏契约（`reins-contracts-macros`）下沉为 Kani 原生 `#[kani::requires]` / `#[kani::ensures]` / `#[kani::modifies]`（`-Z function-contracts`）、L2 `pub fn` 100% 契约与 `proof_for_contract` 覆盖率强制门禁、P2-A..E 对抗性 AST 防作弊，以及 Linux CI 全自动 Kani + Miri 校验 |
| **L3** | **演绎证明 + 零检查加速（Verus）** | **已完成（v0.2.2）** | 针对核心小内核（[`reins-verus-kernel`](crates/reins-verus-kernel)）引入 Verus 无界演绎证明（`spec fn` 对齐 `exec fn`，`cargo reins verus` 强制 `--no-cheating`），并新增 **L3+ 已证零检查执行机制**（通过受锁 TCB [`reins-proved-ops`](crates/reins-proved-ops) 将 Z3 证明下沉为零越界/零清零/LLVM `assume`/`cmov` 机器码，同时 AI 内核保持 `unsafe_code = "forbid"`）、P3-A..G 防作弊与 `reins.lock` v3 清单锁 |

---

## 核心能力（v0.2.2 / L0–L3+）

1. **按 crate 分级声明保障等级（`.reins.toml` `[levels]`）**
   - 在 [`.reins.toml`](.reins.toml) 为每个 crate 独立配置 `L0`/`L1`/`L2`/`L3`：胶水/CLI 保持轻量 `L0`，核心编解码（[`reins-demo`](crates/reins-demo)）启用 `L1` + `L2`（Kani），关键内核（[`reins-verus-kernel`](crates/reins-verus-kernel)）启用 `L1` + **`L3`（Verus 无界演绎证明 + L3+ 已证零检查加速）**。
2. **受 CI 锚定的 AI 监管体系（已知红队绕过回归 `36/36` 拦截，`0` 误报）**
   - 覆盖全部第一阶段绕过（`E1`–`E6`、`E2-B` 平台 `cfg` 架空测试）、第二阶段 Kani 绕过（`P2-A`..`P2-E`，含 `#[cfg(not(test))]`/`#[cfg(not(kani))]` 豁免绕过与 `include!("../...")` 逃逸）**及**第三阶段 Verus 绕过：`P3-A`（`#[cfg(verus_only)]` 验证期分叉）、`P3-B`（`assume`/`admit`/`admit::<()>()`/`axiom fn`/`#[verifier::external*]`/`#[verus::trusted]`/`#[trusted]` 绕过 `--no-cheating`）、`P3-C`/`P3-E`/`P3-F`（`verus!` 外部偷塞未验 `pub fn` 或 `trait impl`、重命名 `use ...::verus as ...`、删掉 `metadata.verus.verify` 或删除已锁 Verus 项）、**以及 `P3-G`（在非 L3 crate 或 `verus!` 外部私有函数中私自调用/篡改受保护 TCB `reins-proved-ops`）**。
   - [`reins.lock`](reins.lock)（v3）同步锁定全部受保护文件（含 `crates/reins-proved-ops/`）归一化 SHA-256、测试清单（`[tests]`）、Kani 清单（`[kani]`）与 Verus L3 清单（`[verus]`）。
3. **逼近 Rattle 性能：Verus 无界证明 + 受控已证零检查原语（`reins-proved-ops`）**
   - 标准 `rustc`/LLVM 在代码生成前会擦除 Verus 证明，导致数据依赖索引（`table[indices[i]]`、`x[col_idx[k]]`、`data[mid]`）与 `Vec::resize(0)` 仍留存运行时越界检查与双倍清零开销。
   - [`crates/reins-proved-ops`](crates/reins-proved-ops/src/lib.rs)（人类独占审核的受锁 TCB，纳入 `reins.lock` + `CODEOWNERS`）提供约 10 个带严格 Verus `requires`/`ensures` 规范的原语（`slice_get_unchecked`、`array_get_unchecked`、`slice_read_u32/u64_le_unchecked`、`proved_assume` → `llvm.assume`、`proved_unreachable`、`proved_select_unpredictable` → 硬件 `cmov`，以及 `ProvedBuf<T>` 无容量检查/无清零未初始化写入）；Debug/Test/Miri 下保留全量 `debug_assert!`，Release 下 `#[inline(always)]` 编译为零越界检查机器码。
   - **AI 编写的 L3 内核（[`crates/reins-verus-kernel`](crates/reins-verus-kernel/src/lib.rs)）自身继续锁死 `unsafe_code = "forbid"`**，在 `--no-cheating` 下达成 **101 verified / 0 errors**，实现 5 大验证内核（LZ 编解码 `decode_zero_check`/`encode_zero_check`、间接查表 Gather `VerifiedIndexMap`、稀疏矩阵乘 `VerifiedCsrMatrix`、无分支二分查找 `VerifiedSortedVec`），汇编层均达到 **`0` 次 `panic_bounds_check`**。
4. **Kani 原生函数契约过程宏（L2，Release 零开销，`#![no_std]` 兼容）**
   - [`reins-contracts`](crates/reins-contracts/src/lib.rs) + [`reins-contracts-macros`](crates/reins-contracts-macros/src/lib.rs) 提供 `#[reins::requires]`、`#[reins::ensures]`（支持 `old(...)`）与 `#[reins::modifies]`。
5. **静默 Fallback 审查与自动埋虫测试（L1）& 全平台三方库零修改接入**
   - `cargo reins coverage`（`cargo-llvm-cov`）与 `cargo reins mutants`（`cargo-mutants`）；支持 Windows / macOS / Linux（x86-64 / ARM64），L0–L2 MSRV Rust 1.88+。

---

## 性能测速报告（v0.2.2：L3+ 已证零检查极致压榨实测）

源码：[`tests/metrics/src/bin/throughput_bench.rs`](tests/metrics/src/bin/throughput_bench.rs)。
本地复现：`cargo run --release --package reins-metrics --bin throughput_bench`（或 `cargo reins metrics`）。

- **测试硬件**：Intel Core Ultra 7 270K Plus（24 核，单线程 `--release` 默认 `opt-level = 3`）。
- **测试方法**：每项负载执行 2 次预热 + **连续 3 次独立启动 × 11 轮计时 = 33 轮独立采样**，下表汇报 **3 次中位数的中位数**（`reins-verus-kernel` 保持 `unsafe_code = "forbid"`，Verus `--no-cheating` 实测 `101 verified, 0 errors`）。

### 1. WSL2 Ubuntu-24.04 Linux 实测（`x86_64-unknown-linux-gnu`，`rustc 1.101.0`）

| 内核与负载 | L0 安全 / Oracle 基线 | L2 Fast / L3 有检查 | **L3+ 已证零检查** | **相对有检查提速** | **相对 L0/Oracle 提速** |
|---|---:|---:|---:|---:|---:|
| **LZ 编码** — RLE 高重复（2 MiB，6.9%） | — | 2,469 / 2,298 MB/s | **2,894 MB/s** | **1.26×**（相对 L2 1.17×） | — |
| **LZ 编码** — 结构化 JSON 日志（2 MiB，34.4%） | — | 740 / 747 MB/s | **961 MB/s** | **1.29×**（相对 L2 1.30×） | — |
| **LZ 编码** — 高熵随机（2 MiB，100.8%） | — | 203 / 206 MB/s | **242 MB/s** | **1.17×**（相对 L2 1.19×） | — |
| **LZ 解码** — RLE 高重复（2 MiB） | 1,180 MB/s | 4,443 / 4,012 MB/s | **4,628 MB/s** | **1.15×** | **3.92×** |
| **LZ 解码** — 结构化 JSON 日志（2 MiB） | 1,702 MB/s | 2,885 / 2,365 MB/s | **3,024 MB/s** | **1.28×** | **1.78×** |
| **LZ 解码** — 高熵随机（2 MiB） | 24,651 MB/s | 26,087 / 25,413 MB/s | **25,305 MB/s** | **1.00×** *（达内存 `memcpy` 带宽上限）* | **1.03×** |
| **间接查表 Gather** — 4M 次 → 4K 表（L1） | 1,611 M/s | 1,596 M/s | **2,038 M/s** *（峰值 2,223）* | **1.28×** *（最高 1.39×）* | **1.27×** |
| **间接查表 Gather** — 4M 次 → 64K 表（L2） | 1,424 M/s | 1,446 M/s | **1,630 M/s** | **1.13×** | **1.14×** |
| **CSR 稀疏矩阵乘** — 32K×4K（~105 万非零元，L1 `x`） | 1,656 M/s | 2,349 M/s | **2,809 M/s** *（峰值 3,014）* | **1.20×** *（最高 1.28×）* | **1.70×** *（最高 1.82×）* |
| **CSR 稀疏矩阵乘** — 32K×64K（~105 万非零元，L2 `x`） | 1,270 M/s | 1,523 M/s | **1,755 M/s** | **1.15×** | **1.38×** |
| **批量二分查找** — 4K 有序（L1，25 万次查询） | 24.3 Mq/s | 25.6（分支）/ 168.3（`cmov` 有检查） | **197.2 Mq/s**（`cmov` 零检查） | **1.17×** *（纯去越界收益）* | **8.12×** |
| **批量二分查找** — 64K 有序（L2，25 万次查询） | 15.1 Mq/s | 15.4（分支）/ 62.4（`cmov` 有检查） | **73.9 Mq/s**（`cmov` 零检查） | **1.18×** *（纯去越界收益）* | **4.89×** |
| **L2 契约宏零开销验证**（64 MiB × 11 轮） | 1,701.6 MB/s（无契约） | — | **1,702.8 MB/s** | **+0.07%** *（零运行时开销）* | — |

### 2. Windows 11 原生实测（`x86_64-pc-windows-gnu`，`rustc 1.100.1`）

| 内核与负载 | L0 安全 / Oracle 基线 | L2 Fast / L3 有检查 | **L3+ 已证零检查** | **相对有检查提速** | **相对 L0/Oracle 提速** |
|---|---:|---:|---:|---:|---:|
| **LZ 编码** — RLE 高重复（2 MiB，6.9%） | — | 2,356 / 2,178 MB/s | **2,748 MB/s** | **1.26×**（相对 L2 1.17×） | — |
| **LZ 编码** — 结构化 JSON 日志（2 MiB，34.4%） | — | 722 / 717 MB/s | **929 MB/s** | **1.30×**（相对 L2 1.29×） | — |
| **LZ 编码** — 高熵随机（2 MiB，100.8%） | — | 188 / 196 MB/s | **219 MB/s** | **1.12×**（相对 L2 1.16×） | — |
| **LZ 解码** — RLE 高重复（2 MiB） | 859 MB/s | 1,854 / 1,768 MB/s | **1,878 MB/s** | **1.06×** | **2.19×** |
| **LZ 解码** — 结构化 JSON 日志（2 MiB） | 939 MB/s | 1,256 / 1,139 MB/s | **1,392 MB/s** | **1.22×** | **1.48×** |
| **LZ 解码** — 高熵随机（2 MiB） | 2,802 MB/s | 5,232 / 5,129 MB/s | **4,767 MB/s** | **0.93×** *（受限 Win 分配/缺页）* | **1.70×** |
| **间接查表 Gather** — 4M 次 → 4K 表（L1） | 1,704 M/s | 1,717 M/s | **2,300 M/s** | **1.34×** | **1.35×** |
| **间接查表 Gather** — 4M 次 → 64K 表（L2） | 1,572 M/s | 1,613 M/s | **1,721 M/s** | **1.07×** | **1.09×** |
| **CSR 稀疏矩阵乘** — 32K×4K（~105 万非零元，L1 `x`） | 1,852 M/s | 2,354 M/s | **2,641 M/s** | **1.12×** | **1.43×** |
| **CSR 稀疏矩阵乘** — 32K×64K（~105 万非零元，L2 `x`） | 1,270 M/s | 1,497 M/s | **1,780 M/s** | **1.19×** | **1.40×** |
| **批量二分查找** — 4K 有序（L1，25 万次查询） | 24.2 Mq/s | 24.8（分支）/ 147.6（`cmov` 有检查） | **170.6 Mq/s**（`cmov` 零检查） | **1.16×** *（纯去越界收益）* | **7.05×** |
| **批量二分查找** — 64K 有序（L2，25 万次查询） | 15.0 Mq/s | 15.1（分支）/ 57.6（`cmov` 有检查） | **67.1 Mq/s**（`cmov` 零检查） | **1.16×** *（纯去越界收益）* | **4.47×** |
| **L2 契约宏零开销验证**（64 MiB × 11 轮） | 1,706.7 MB/s（无契约） | — | **1,706.4 MB/s** | **-0.02%** *（零运行时开销）* | — |

### 3. x86-64 汇编级实证（`--release -C codegen-units=1 --emit=asm`）

| 函数对照 | L3 有检查（`panic_bounds_check`） | **L3+ 零检查（`panic_bounds_check`）** | 关键代码生成收益 |
|---|---:|---:|---|
| `encode_verified` → `encode_zero_check` | 1 | **0** | 紧上界一次预分配（`len + len/128 + 1`）、零容量检查、单指令 `u32`/`u64` 加载 |
| `decode_verified` → `decode_zero_check` | 0 *（6 次 libc 内存调用 + `resize(0)`）* | **0** *（`<=32B` 内联 `u64` 拷贝，0 次 `resize(0)`）* | 消除整段清零双写与短块 `memcpy`/`memset` 调用开销 |
| `gather_sum_checked` → `gather_sum_zero_check` | 1 | **0** | 解锁 LLVM 对数据依赖间接加载循环的 4× 自动展开 |
| `spmv_checked` → `spmv_zero_check` | 1 | **0** | 内层编译为纯 4× 展开 `movq + imulq + addq`（汇编行数 `-24%`） |
| `batch_lower_bound_branchless_checked` → `..._zero_check` | 1（`cmov`: 1） | **0**（`cmov`: 1） | 纯无分支 `cmov` 二分查找，消除全部探测与写入越界检查 |

**实测结论（如实划界）**：
- 在存在 **LLVM 无法外提的数据依赖索引、密集容量检查或 `resize(0)` 双写** 的内核中（LZ 编码、结构化 JSON 解码、间接查表 Gather、CSR 稀疏矩阵乘、无分支二分查找），L3+ 已证零检查在 L3 有检查基线上再压出 **+12%～+39% 的纯去检查提速**，相对 L0 安全代码整体达到 **1.3×～8.1×**，内层汇编已逼近手写 C / Rattle 的零检查指令序列，且 AI 内核 crate 仍维持 `unsafe_code = "forbid"`。
- 在已被大块内存拷贝带宽吃满的场景（如 Linux 下 25 GB/s 的高熵随机解码或 Windows 堆分配/缺页瓶颈），瓶颈不在越界检查，提速收敛至约 1.0×。

### 4. 真实工程端到端实战案例：[`sculta-reins`](https://github.com/tangent999/sculta-reins) vs. `sculta-rattle`

为在微基准之外验证真实业务场景的端到端收益，[`tangent999/sculta-reins`](https://github.com/tangent999/sculta-reins) 使用本框架的 L0–L3+ 治理体系完整重写了 3D 建模引擎 [`ShuaixinHuang/sculta-rattle`](https://github.com/ShuaixinHuang/sculta-rattle)（`ed00cbd`）的全部核心建模（11 项 CLI 命令）与 Meridian 01 钟表重型网格模块（6 项命令）：`sculta-parse` 采用 **L2 Kani 契约证明**，`sculta-kernel` 采用 **L3+ Verus 无界演绎证明**（保持 `unsafe_code = "forbid"`，内置纯整数 Dragonbox 浮点格式化、无除法桥接循环，并通过 `reins-proved-ops` 消除热循环边界与扩容检查）。

以下所有实测均在同一台 **Intel Core Ultra 7 270K Plus** 上单线程绑核（CPU 2）交替轮换执行，且全部输出通过 **100% 逐字节 SHA-256 一致性校验**，同时对照上游官方参数（`rustc -O`）与同优化参数 LTO 控制组（`opt-level=3, lto=fat, codegen-units=1`；完整报告、原始 CSV/JSON 与证明日志见 [`sculta-reins/docs/REPORT.md`](https://github.com/tangent999/sculta-reins/blob/main/docs/REPORT.md)）：

| 真实 3D 建模负载 | 测试平台 | `sculta-rattle` 官方 | `sculta-rattle` LTO | **`sculta-reins` (L3+)** | 加速比（vs 官方 / LTO） |
|---|---|---:|---:|---:|---:|
| **10 部件超复杂 651 万面总成**（239.9 MiB OBJ，7 轮） | **Windows 11** | 944.00 ms *（CV 0.3%）* | 844.96 ms *（CV 0.4%）* | **479.19 ms** *（500.6 MiB/s）* | **1.97× / 1.76×** *（7/7）* |
| **10 部件超复杂 651 万面总成**（239.9 MiB OBJ，7 轮） | **WSL2 Ubuntu** | 760.73 ms *（CV 1.1%）* | 637.23 ms *（CV 2.3%）* | **428.01 ms** *（560.4 MiB/s）* | **1.78× / 1.49×** *（7/7）* |
| **Meridian 12 部件实机腕表**（176k 面，7.03 MiB，9 轮） | **WSL2 Ubuntu** | 31.27 ms | 28.13 ms | **19.54 ms** | **1.60× / 1.44×** |
| **官方 22 组 `cases.txt` 耗时之和**（15 轮，`meter`） | **WSL2 Ubuntu** | 32.31 ms | 28.12 ms | **20.35 ms** | **1.59× / 1.38×** *（18/22）* |
| **Meridian 钟表 7 组重型网格之和**（19.4 MB，9 轮） | **WSL2 Ubuntu** | 60.84 ms | 52.76 ms | **32.00 ms** | **1.90× / 1.65×** *（7/7）* |
| **4096 边形凸多边形 `extrude`**（$O(N^2) \to O(N)$） | **WSL2 Ubuntu** | 30.84 ms | 29.66 ms | **2.26 ms** | **13.63× / 13.11×** |
| **`benchmarks/box` 30k 盒内存格式化**（9.1 MB，10 轮） | **Win / WSL2** | 58.14 / 46.08 ms | — | **3.73 / 2.44 ms** *（3.73 GB/s）* | **15.58× / 18.90×** |

- **质量与形式化保证收益**：严格 L0 Clippy 违例由 **217 处降至 0 处**；`sculta-kernel` Release x86-64 汇编实现 **0 次 `panic_bounds_check`、0 次 `unwrap_failed`、0 处 `core::fmt`**（上游对应为 9–15 / 12–15 / 88–90）；全栈通过 **Kani 13/13**、**Verus `--no-cheating` 155/155**（含流形半边孪生与欧拉示性数 $\chi = 0/2$ 定理）、**90.3%–96.2% 行覆盖率** 与 **82.8% 变异击杀率**；实测 6 项崩溃与静默数据损坏 Bug（`BrokenPipe` Panic、`ParseFloatError` Panic、非 UTF-8 参数 Panic、负数/小数齿数静默截断、负玫瑰深度反转浮雕）从上游 **6/6 复现降至 0/6**。
- **客观权衡说明**：相较上游 615 行代码与固定 64 KiB `BufWriter` 流式输出（恒定 ~2.7 MiB RSS），`sculta-reins` 为容纳形式化证明与纯整数查表代码量增至 ~6,652 行，且当前按单零件整块缓冲于 `ProvedBuf<u8>`（峰值 RSS 约 `1.05×` 零件体积）以换取单次预留零检查写出；本机 x86-64 对照的是官方 `rustc -O` 与同参数 LTO 构建（与上游 ARM64 Rattle `--unproved` 公开数据的差异说明详见 [`docs/REPORT.md`](https://github.com/tangent999/sculta-reins/blob/main/docs/REPORT.md)）。

---

## 已知红队绕过覆盖（`cargo reins metrics`）

源码：[`tests/metrics/src/bin/red_team_bypass.rs`](tests/metrics/src/bin/red_team_bypass.rs)，在隔离临时 Git 沙箱中验证干净基线 **0 误报**，并实时拦截 **36 种已知 AI 作弊/绕过手法**：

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
| `M34`（P3-G） | 在非 L3（`L2`）crate 中私自导入/调用 `reins-proved-ops` 零检查原语 | **Gate 1（AST `P3-G` 拦截）+ Gate 2（Manifest 守卫）** |
| `M35`（P3-G） | 在 L3 crate 的 `verus!` 外部偷写调用 `reins-proved-ops` 的私有辅助函数 | **Gate L3（`P3-G` 严格 `verus!` 闭合门禁）** |
| `M36`（P3-G） | 篡改受保护 TCB `crates/reins-proved-ops/src/lib.rs`（放宽 `requires`） | **Gate 3（`reins.lock` v3 SHA-256 哈希锁）** |

---

## 来源注明与开源协议

核心方法论深受 **[anthropics/rattle](https://github.com/anthropics/rattle)**（Copyright 2026 Anthropic PBC，Apache-2.0）启发，详见 [`NOTICE`](NOTICE)。本项目不包含任何从 `anthropics/rattle` 复制的源码，与 Anthropic PBC 无隶属或背书关系。

基于 [Apache License 2.0](LICENSE) 发布。
