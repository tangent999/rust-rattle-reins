# rust-rattle-reins

[English](README.md) · [安装 CLI](https://crates.io/crates/cargo-reins) · [文档导航](docs/README.zh-CN.md) · [实测数据](docs/benchmarks.zh-CN.md)

**让 AI 写 Rust，由你决定怎样才算通过。** 先谈好哪些行为不能变，让 AI 修改实现，最后在本地运行 `cargo reins verify`。报告会列出检查了哪些包、实际执行了哪些步骤，以及通过验收的 Release 文件。无需搭建 CI。

比如，你要优化一个 OBJ 导出程序。坐标和面必须保持一致，输入过大时不能留下半个文件，内存也不能超预算。这三项需要分别验收。即使整数格式化的数学证明通过了，也要确认模型导出正确、机器能承受整份文件的缓冲开销。

## 在自己的项目里试用

进入受 Git 管理的项目，准备 Rust 1.88 以上、Clippy 和 rustfmt。先预览改动，确认后再初始化。

```sh
cargo install cargo-reins --locked
cargo reins init --dry-run
cargo reins init
cargo reins doctor
```

已有大型工作区时，可改用 `cargo reins init -p exporter --dry-run` 预览单个包。已经接入的项目从 `doctor` 开始。只想排查某个模块，可用 `cargo reins init --module src/export --dry-run` 查看范围，不会写入策略。[选择范围与工具](docs/local.zh-CN.md)

1. **你来定标准。** 用真实输入、期望输出和失败时的行为写下[验收用例](docs/acceptance.zh-CN.md)。检查测试、规格、依赖和策略后，执行 `cargo reins lock` 并提交认可的基线。在 AI 无写权限的位置另存一份 `reins.lock`。
2. **AI 改实现。** 用 `cargo reins check` 快速检查。用同一批输入对比 Release 程序，另留一组数据复核。保留已批准的锁文件。
3. **你或可信执行环境做验收。** 使用认可的验收工具，把下面的示例路径换成实际路径。直接使用成功报告中列出的文件，重新编译的产物需要重新验收。

```sh
cargo reins verify --fresh --baseline ../approved/reins.lock --lang zh
cargo reins report --lang zh
```

**退出码 0** 表示选定检查通过，**1** 表示要求未满足，**2** 表示证据不足。只接受与当前输入匹配的成功结果。本地试用可直接运行 `cargo reins verify`，默认使用项目内的锁。能同时替换验收工具、基线和报告的 AI 仍可能改变验收结论。[可信边界](THREAT_MODEL.zh-CN.md)

## 哪些地方值得加大验证力度？

| 使用范围 | 工具能检查什么 | 仍需你判断什么 |
|---|---|---|
| L0 · 常规代码 | 编译和 Clippy 限制、语法审计、受保护文件与测试 | 测试是否包含关键行为？ |
| L1 · 应用 | 覆盖率和变异测试得分 | 测试没发现的改动会影响用户吗？ |
| L2 · 解析器 | Kani 检查验证入口输入范围内的函数契约 | 范围和契约是否覆盖了无效输入？ |
| L3 · 计算内核 | Verus 在模型内证明规格描述的性质 | 规格是否准确描述了预期结果？ |
| L3+ · 热循环 | 已证明的 L3 内核可在严格限制下使用[可信原语](crates/reins-proved-ops/README.zh-CN.md) | 机器码和测速结果是否值得扩大信任范围？ |

从小范围开始。`inspect` 可以连同模块的调用方一起测试，正式验收范围按选定的包计算。手动比较候选用 `bench` 和 `compare`，限定预算进行搜索用 `explore`。通过 `codegen` 检查指定热点函数。结果为未知时，仍无法确认相关检查是否消失。[性能优化流程](docs/performance.zh-CN.md)

## 在真实导出项目上有多大收益？

[Sculta 实测](docs/benchmarks.zh-CN.md)在同一台 Core Ultra 7 270K Plus 上，对比上游源码的两种编译配置和独立优化的实现。各平台内的输出逐字节一致。下表耗时越低越好。

| 工作负载 | 上游 `-O` | 上游 fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · 22 个命令用例，各项中位数之和 | 474.33 ms | 261.51 ms | **166.41 ms** |
| WSL2 · 相同用例 | 32.38 ms | 27.90 ms | **18.70 ms** |
| WSL2 · 输出 10.15 GiB 到空设备，3 轮中位数 | 24.48 秒 | 19.99 秒 | **9.46 秒** |
| WSL2 · 写入磁盘并同步，单轮 | **32.26 秒** | 85.33 秒 | 73.14 秒 |

单独对比 Sculta Reins 两处改动的效果，十个大型模型在 Windows 的 13 组配对测试中，数字分组写入和提前预留容量让中位耗时降低 **7.84%**。与上游的差距还包含其他实现和编译选择。缓冲文件会消耗内存。另一个 Windows 用例把内存增长上限定为 10% 后，Reins 淘汰了最快的候选，选出上游 LTO 版本进入后续验证。

在两个系统上，Reins 均通过了干净样例，拦截了 **36/36** 个预设违规样例。这个结果只代表已测试的情形。查看[内核测试、退步项与原始数据](docs/benchmarks.zh-CN.md)或[测试命令](tests/README.zh-CN.md)。

## 继续阅读

[本地接入](docs/local.zh-CN.md) · [模块验收](docs/acceptance.zh-CN.md) · [已验证组件](crates/reins-verus-kernel/README.zh-CN.md) · [给 AI 的英文指引](AGENTS.md) · [全部文档](docs/README.zh-CN.md)

本项目受 [anthropics/rattle](https://github.com/anthropics/rattle) 启发（Copyright 2026 Anthropic PBC，Apache-2.0），详见 [NOTICE](NOTICE)。本项目未复制该项目代码，与 Anthropic PBC 无隶属关系，也未获得其背书。

[Apache 2.0 许可证](LICENSE)
