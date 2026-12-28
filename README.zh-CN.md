# rust-rattle-reins

[English](README.md) · [快速上手](#快速上手) · [核心功能](#核心功能) · [实测对比](#实测对比) · [中文文档](docs/README.zh-CN.md) · [crates.io](https://crates.io/crates/cargo-reins)

**Reins 是一个 Cargo 插件，用来验收 AI 生成的 Rust 代码，并在保证行为一致的前提下优化性能。**

你可以按包设置 L0–L3 四个验证等级，从限制 `unsafe`、防止跳过测试，到用 Kani 和 Verus 证明关键函数满足约定。运行 `cargo reins verify`，就能看到实际执行了哪些检查、失败在哪一步，以及通过验收的 Release 文件在哪里。

## 核心思路

假设你让 AI 优化一个文件导出程序。新实现把吞吐量提高了一倍，正常输入的测试也全过了。可是，读到最后一条记录才发现输入有误时，它已经覆盖了原文件。**怎样才能在交付前发现这个问题？**

1. **先定义正确行为。** 给出一份已有文件和一组错误输入，要求程序以退出码 1 结束，原文件逐字节不变。Reins 会用实际交付的 Release 程序运行[这个用例](reins-acceptance.toml)。
2. **把验收标准和实现分开。** 你确认规则、测试和规格，AI 负责改实现。`reins.lock` 记录受保护文件的摘要，以及测试和证明的清单。Reins 会据此检查是否有人放宽规则、跳过测试或删掉证明。
3. **把证明用在最值得优化的代码上。** 整个应用可以先做常规检查，只给解析器加契约，给热点循环做数学证明。最后用同一批输入比较输出、耗时和峰值内存。

Windows 和 WSL2 上的回归测试均拦截了 **36/36 个预设违规样例**。在 Sculta 的十个大型模型上，同一组改动在两次 Windows 测试中分别将导出耗时缩短了 **7.84% 和 5.93%**。[下文列出了对照组、变慢的用例和内存开销。](#实测对比)

## 快速上手

需要 Git、Rust 1.88 或更高版本、Clippy 和 rustfmt。默认等级 L0 可以在本地运行，无需 CI、Python、Kani 或 Verus。

### 用新项目跑通第一次验收

在本仓库之外找一个空目录。下面用 Cargo 自带的 Hello World 做实验，已有项目请看[接入指南](docs/local.zh-CN.md)。

```sh
cargo install cargo-reins --locked
cargo new --bin --vcs git hello-reins
cd hello-reins
cargo reins init --dry-run
cargo reins init
```

在 `Cargo.toml` 旁新建 `reins-acceptance.toml`，写下对程序输出的要求。

```toml
[[case]]
id = "greeting"
requirement = "输出问候语，末尾恰好一个换行符"
bin = "hello-reins"
args = []
stdout = "Hello, world!\n"
```

运行以下命令。这里的 `git add .` 只用于刚创建的示例项目。实际项目中，先审查改动，再由你或你授权的人生成并提交基线。

```sh
cargo reins doctor --lang zh
cargo reins lock
git add .
git commit -m "Record the Reins baseline"
cargo reins verify --lang zh
```

成功后，报告会列出 `hello-reins`、`check`、`release-check` 和通过验收的程序路径。

**试着把 `src/main.rs` 中字符串末尾的 `world!` 改成 `world?`，再分别运行 `cargo test` 和 `cargo reins verify`。** 示例项目还没有单元测试，`cargo test` 和 `cargo reins check` 都会通过。`verify` 会指出 `greeting` 用例的标准输出不匹配。把感叹号改回来，重新运行 `verify` 即可。不需要重建锁。

### 只检查现有项目的一部分

```sh
cargo reins init -p exporter --dry-run
cargo reins inspect --module src/export --test-filter exports --caller ui
```

两条命令可独立使用。第一条命令预览单独接入 `exporter` 包时会修改哪些文件。第二条检查 `src/export`，运行名称匹配 `exports` 的测试，并运行调用方 `ui` 的测试。请换成你的包名和路径。**模块检查适合日常开发，正式验收按包执行。** [查看工作区示例](docs/acceptance.zh-CN.md)

## 核心功能

### 按包选择验证强度

在 [`.reins.toml`](.reins.toml) 的 `[levels]` 中为不同包指定等级。验收范围内未指定等级的包默认使用 L0。

| 等级 | 适合的代码 | 增加了哪些检查 |
|---|---|---|
| **L0** 编译限制与审计 | 命令行、业务逻辑 | Rust 和 Clippy 的 `forbid` 规则、源码语法树审计、配置与锁文件核对、测试 |
| **L1** 测试质量 | 核心业务、导出流程 | 统计行和区域覆盖率，用变异测试检查代码被故意改错时测试能否发现 |
| **L2** 有界证明 | 解析器、协议、整数转换 | 用 Kani 检查函数在指定输入范围和循环展开界限内是否满足契约 |
| **L3** 演绎证明 | 编解码、查表、数值内核 | 用 Verus 证明规格描述的性质，例如任意长度的输入编码后都能按规格还原 |

L2 和 L3 在 L1 基础上采用不同的证明方法。L3 默认不要求再跑 Kani。**L3+** 是在 L3 内核中使用[受审查的底层操作](crates/reins-proved-ops/README.zh-CN.md)进行优化，配置仍写 `L3`。

### Reins 能发现哪些取巧行为？

| 改动 | 检查方法 | 实测样例 |
|---|---|---|
| 用属性压掉警告、跳过失败的测试 | 检查 Rust 语法树和测试清单 | M01、M02、M33 |
| 放宽 Cargo 编译限制、修改参考实现 | 检查清单继承关系和受保护文件摘要 | M08、M09、M15 |
| 只在验证时走另一套实现，或删除证明入口 | 比对条件编译路径、契约覆盖和证明清单 | M19、M21、M22、M27 |
| 绕开 Verus 证明，或在未验证代码里调用受限原语 | 检查证明代码、包依赖和宏边界 | M24、M26、M34、M35 |

[Windows 实测记录](docs/data/windows/metrics-050.txt)和 [WSL2 实测记录](docs/data/wsl/metrics-050.txt)均包含干净对照和全部 36 个样例。若 AI 能同时改写验收工具、基线和报告，本地检查仍可能失去约束力。[如何独立保管基线](THREAT_MODEL.zh-CN.md)

### 数学证明为什么有助于优化？

以批量二分查找为例。构造 [`VerifiedSortedVec`](crates/reins-verus-kernel/src/perf_kernels.rs) 时先检查数据是否有序，之后可以复用这个条件。Verus 证明查找结果符合规格。开发者可以据此尝试不同的索引和分支写法，同时让内核继续禁止 `unsafe`。

证明不会自动让编译器删除检查。底层操作仍保留必要的安全检查。用 `codegen` 看指定函数的机器码，再用 `bench` 测实际收益。如果只想调用现成的查找、编解码或十进制输出函数，可以[直接使用内核库](crates/reins-verus-kernel/README.zh-CN.md)，本机无需安装 Verus。

## 实测对比

测试机为 Intel Core Ultra 7 270K Plus。Windows 11 和 WSL2 分别测试。以下数据只在同一行内比较。

### 内核吞吐量

Release 构建，11 轮中位数，越高越好。两种实现都经过验证。表中比较保留常规检查的 L3 实现和使用受审查原语的 L3+ 实现。

| 平台与负载 | L3 | L3+ | 吞吐量比 |
|---|---:|---:|---:|
| Windows · 4K 有序表批量查找 | 8,910 万次/秒 | 15,230 万次/秒 | **1.71×** |
| WSL2 · 4K 有序表批量查找 | 16,580 万次/秒 | 25,960 万次/秒 | **1.57×** |
| WSL2 · 间接查表，4K 表 | 16.88 亿次/秒 | 20.87 亿次/秒 | 1.24× |
| WSL2 · LZ 编码，JSON 日志 | 751 MB/s | 991 MB/s | 1.32× |
| WSL2 · LZ 解码，随机数据 | 25,867 MB/s | 24,436 MB/s | **0.94×** |

两种查找实现都使用条件移动，L3+ 还在一个线程内交错执行四次查询。编解码也有算法差异。表中倍率反映了这些改动的综合效果。随机数据解码反而变慢，说明需要按实际负载选择实现。

### 真实项目 · Sculta 三维模型导出

用同一份上游源码分别编译普通优化版和启用链接时优化的 fat LTO 版，再与 [Sculta Reins](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3) 比较。三组程序在各自平台上输出一致。耗时越低越好。

| 工作负载 | 上游 `-O` | 上游 fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · 22 个命令，各项中位耗时之和 | 474.326 ms | 261.505 ms | **166.413 ms** |
| WSL2 · 同样 22 个命令 | 32.377 ms | 27.902 ms | **18.698 ms** |
| Windows · 10 个大型模型写文件，7 轮中位数 | 1,121.576 ms | 942.684 ms | **436.974 ms** |
| WSL2 · 10.15 GiB 输出到空设备，3 轮中位数 | 24.48 s | 19.99 s | **9.46 s** |
| WSL2 · 10.15 GiB 写盘并同步，单轮 | **32.26 s** | 85.33 s | 73.14 s |

与上游的差距包含算法、缓冲方式和构建配置的影响。单独测试**数字分组写入和预留输出容量**这两处改动，十个大型模型两次各测 13 组，候选实现每组都更快。小型钟表零件的结果则从快 1.47% 变为慢 3.76%。

**速度也有代价。** WSL2 大文件测试中观测到的单进程峰值内存从约 2.6 MiB 升至 750 MiB。另一次 Windows 测试把内存增长上限定为 10%，`cargo reins bench` 淘汰了最快的候选，选出上游 LTO 版进入下一步验证。[完整报告、原始数据和复现步骤](docs/benchmarks.zh-CN.md)

## 常用命令

| 目标 | 命令 |
|---|---|
| 查看选中的包、等级和缺少的工具 | `cargo reins doctor --lang zh` |
| 开发时快速检查 / 正式验收 / 回看报告 | `cargo reins check` · `cargo reins verify` · `cargo reins report` |
| 对比验收要求有没有被放宽 | `cargo reins spec --proposal candidate.toml` |
| 单独跑覆盖率、变异测试或证明 | `cargo reins coverage` · `cargo reins mutants` · `cargo reins kani` · `cargo reins verus` |
| 比较指定程序 / 在预算内筛选候选 | `cargo reins bench plan.toml` · `cargo reins explore plan.toml` |
| 在本仓库复现违规样例和内核性能测试 | `cargo reins metrics` |

如果项目已经接入 Reins，可以这样给 AI 布置任务。

> 只优化导出模块，不改验收基线。正常输入时输出要逐字节一致，输入无效时原文件必须保持不变。峰值内存最多增加 10%。请对比两个 Release 程序，运行 `cargo reins verify`，给出程序路径、验收报告和每轮耗时。没有稳定收益就保留原实现。

[文档导航](docs/README.zh-CN.md) · [性能优化指南](docs/performance.zh-CN.md) · [运行测试](tests/README.zh-CN.md) · [Agent 工作约定（英文）](AGENTS.md)

## 项目来源与许可

本项目受 Anthropic 的 [Rattle](https://github.com/anthropics/rattle) 启发，将分级验证和基于证明的优化方法用于标准 Cargo 项目。Reins 未复制 Rattle 的源码，与 Anthropic PBC 无隶属关系，也未获得其背书。版权说明见 [NOTICE](NOTICE)。采用 [Apache-2.0 许可证](LICENSE)。
