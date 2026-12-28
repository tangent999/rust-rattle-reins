# 本地验收

[English](local.md) · [文档目录](README.zh-CN.md)

## 1. 安装工具

在 Git 项目中使用 Rust 1.88 或更高版本。L0 需要 Cargo、Clippy 和 rustfmt。在自己的应用目录执行以下命令。Reins 源码仓库里的 `cargo reins` 会使用本地开发版本。

```sh
cargo install cargo-reins --locked
cargo reins --version
cargo reins doctor --lang zh
```

`doctor` 会列出实际选择的范围、检查项和工具版本。可选的 `setup` 命令需要 Python 3.11 或更高版本，默认只展示计划和空间估算。核对后再决定是否使用 `--apply`。Windows 上的 Kani 由 WSL 执行。GNU 目标也使用 WSL 跑覆盖率和变异测试，MSVC 设置 `REINS_WSL` 后也能走相同流程。两边须安装相同版本的 CLI。Verus、离线复验和临时切换工具链见[工具选择](performance.zh-CN.md)。

## 2. 根据项目选一个入口

| 起点 | 命令 | 接下来做什么 |
|---|---|---|
| 新项目 | `cargo reins init --dry-run` | 检查改动，确认后运行 `cargo reins init` |
| 大型工作区 | `cargo reins init -p exporter -p geometry --dry-run` | 核对所选包名后再去掉 `--dry-run` |
| 只有一个函数慢 | `cargo reins init --module src/export --dry-run` | 查看所属包和调用方，再改代码 |
| 已接入 | `cargo reins doctor --lang zh` | 保留已有策略和基线 |

`init` 生成英文 Agent 指令，基线需要单独批准。用 `cargo reins inspect --module src/export --test-filter exports --caller ui` 做定向检查。正式验收仍按包执行。没有选中的界面包不能继承计算内核的证明。

## 3. 写明结果，审阅基线

先写[行为约定](acceptance.zh-CN.md)，包括输入范围、预期字节、错误行为和允许误差。写文件的程序可以用 `reins-acceptance.toml` 的 `file_before` 和 `file_after` 检查导出失败时已有文件是否保持原样。每个样例都在新目录运行，直接进程默认超时为 30 秒。

核对 `Cargo.toml`、`.reins.toml`、测试、规格和可信依赖。只有项目所有者或明确获得授权的人才应执行 `cargo reins lock` 并提交审阅后的基线。把 `reins.lock` 的副本放在项目外，由独立权限保管。改需求前，用 `cargo reins spec --proposal candidate.toml --lang zh` 先看影响。

## 4. 验收实际使用的程序

```sh
cargo reins check
cargo reins verify --fresh --baseline ../approved/reins.lock --lang zh
cargo reins report --lang zh
```

把外部锁路径换成你保存的位置。省略 `--baseline` 时使用项目内的锁。自动化程序可加 `--json`。保存带编号的报告、日志和 Release 文件，直接使用报告指向的程序。重新编译生成的文件需要重新验收。用 `report` 检查输入和产物是否过期。

| 退出码 | 如何处理 |
|---|---|
| 0 | 在报告列明的范围内使用已核对的文件 |
| 1 | 处理失败的要求或实现，再次验收 |
| 2 | 补齐缺少的工具、超时或无法判断的必需项等证据 |

`check`、`doctor` 和 `inspect` 成功都不能批准交付。一次失败后不要拿上次的成功记录代替。要独立验收，请通过绝对路径运行由你保管、Agent 无权修改的验收工具。

## 5. 排查未完成项

Linux 变异测试使用 util-linux 的 `prlimit`，同时运行一到三个工作进程。512–2048 MiB 的地址空间限制分别作用于各测试进程，包括未做变异的基准测试。编译器和整机不受该上限约束。内存分配失败不会获得捕获分数。请检查 `mutants.log` 并补齐证据。确认低于门槛时仍判为失败。参阅[信任边界](../THREAT_MODEL.zh-CN.md)和[证明复用](performance.zh-CN.md)。
