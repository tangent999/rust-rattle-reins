# 怎样判断一次优化值不值得保留

[English](performance.md) · [文档导航](README.zh-CN.md) · [实测数据](benchmarks.zh-CN.md)

[Sculta 的一次实测](data/windows/bezel.json)中，有个候选把耗时从 90 毫秒降到了 31 毫秒，但峰值内存超过原来的 5 倍。在“内存最多增加 10%”的约束下，Reins 选中了另一个程序。

| 你想知道什么 | 用什么命令 | 能得到什么 |
|---|---|---|
| 手里的两个程序哪个更好？ | `bench` 和 `compare` | 输出是否一致、耗时波动和峰值内存 |
| AI 提供的几个方案中，哪个达标且通过验收？ | `explore` | 与测速程序对应的验收结果，或保留原版的原因 |
| 编译后的某个函数中还能看到指定检查吗？ | `codegen` | 针对该程序中这个函数的机器码分析结果 |

这些可选命令需要 Python 3.11 或更高版本，只用标准库。构建脚本和候选程序都会以当前用户权限运行，请使用可信的程序和工作区。

## 手动对比两个 Release 程序

先用相同的编译器、目标平台、功能开关和优化参数构建两个程序。保存原程序，另建目录，放入两个可执行文件、一份有代表性的标准输入 `sample.in` 和你认可的标准输出 `sample.out`。在同一目录新建 `plan.toml`。Windows 下给两个程序路径加上 `.exe`。

```toml
build = "cargo build --release --locked"
input = "sample.in"
expected = "sample.out"
rounds = 11
warmup = 2
min_gain_pct = 5
max_rss_growth_pct = 10
threads = 1
seconds = 1800
max_candidates = 10
strategies = ["buffer", "layout"]

[[candidate]]
name = "original"
program = "./before"

[[candidate]]
name = "buffer"
program = "./after"
strategy = "buffer"
```

第一个候选是对照组。路径相对于计划文件所在目录解析。`build` 用来记录构建命令，测速前需要先编译好程序。

```sh
cargo reins bench plan.toml --out run.json
cargo reins compare run.json
```

每次测速都要换一个新的报告文件名。程序从空目录启动，通过标准输入读取样本。退出码必须为 0，标准输出必须逐字节一致。计时包含进程启动和输入输出。错误消息和文件变化请另外写成[验收用例](acceptance.zh-CN.md)。

### 怎么读筛选结果

| 结果 | 含义 |
|---|---|
| `eligible` | 该负载的耗时和内存都达标了 |
| `uncertain` | 两个中位数的差距不超过双方中位绝对偏差（MAD）之和的两倍，暂时无法认定有收益 |
| `below_target` | 耗时降幅没有达到要求 |
| `over_memory_limit` | 峰值内存增长超出限制 |
| `missing_memory_measurement` | 缺少判断内存是否达标所需的数据 |

请在同一台机器上比较。`max_kib` 只统计直接启动的进程，Windows 取工作集峰值，Unix 使用 `wait4`。除了中位数，还要看每轮数据 `samples_ns` 和波动指标 `mad_ns`。测速获胜的程序仍需正式验收。跨次比较时，每次保留各自的对照组，`compare` 需要兼容的第 3 版测速报告。

想分清初始化和重复调用各花了多少时间，可以增加名为 `construction` 和 `reuse` 的 `[[workload]]`，分别设置 `input`、`expected` 和可选的 `args`。额外参数会追加到每个程序的参数后。在**第一个表之前**加上 `required = ["reuse"]`，就能同时要求端到端和复用场景达到提速目标。所有负载都必须满足输出和内存要求。

## 让 AI 准备多个方案

先给 AI 规定时间预算和允许修改的范围，让它定位热点，再为各个实现准备独立的工作区。Reins 负责测量和验收，代码由 AI 或开发者编写，最终合并由你决定。

使用 `explore` 时，给上面的计划补充两处信息。

1. 在**第一个 `[[candidate]]` 之前**插入下面这段配置。将批准的 `reins.lock` 副本保存为 `approved.lock`。预留一份没有参与调优的验证样本，它的内容必须与 `sample.in` 不同。

```toml
baseline = "approved.lock"

[[workload]]
name = "holdout"
input = "reserved.in"
expected = "reserved.out"
```

2. 在**第二个候选**的表内加上 `workspace = "../candidate"` 和 `bin = "exporter"`，按实际工作区路径和程序名填写。其他备选实现也要分别填写。如果只允许修改某些模块，在计划文件最前面添加 `modules = ["src/export"]` 和 `base_commit`，后者填写完整的 Git 提交号。

```sh
cargo reins explore plan.toml --seal
cargo reins explore plan.toml --pin REVIEWED_DIGEST --out selection.json --require-gain
```

先看第一条命令输出的 `pin`。核对计划、外部锁、待测程序、输入和预期输出后，把这个值填到第二条命令的 `REVIEWED_DIGEST` 位置。文件有变化时，先看哪里变了，再决定是否认可新摘要。

Reins 先检查输出，再交替运行对照组和候选。端到端测试和预留样本都要达到目标。候选数量或时间用完后停止筛选，入选者的完整验收另行计时。只有看到 `verified_candidate`，且交付文件的哈希与测速程序一致时，才考虑替换原程序。请一并保存报告旁的证据目录。

加上 `--require-gain` 后，未达到性能目标会返回 1。不加时，保留原版也可以算一次正常完成的实验。证据不足或超时可能返回 2。线程配置通过环境变量传给 Rayon、OpenMP 和 OpenBLAS。其他线程、Git 忽略的文件，以及候选是否真的采用了声明的策略，仍需单独检查。

## 查看热点函数的机器码

```sh
cargo reins codegen BINARY SYMBOL --require-no-direct-bounds --forbid allocation
```

把 `BINARY` 换成通过验收的 Release 文件，`SYMBOL` 换成 LLVM 工具或 objdump 可以定位的函数符号。找到禁止的直接引用会导致检查失败。符号缺失、重名、指令无法解码或跳转目标不明时，可能返回 `unknown`（退出码 2）。没有发现直接引用也只代表当前函数。分支、除法、向量寄存器、清零和格式化的统计可作为继续排查的线索。

如果要求验收时检查指定函数是否直接引用边界检查，请在 `reins-acceptance.toml` 中添加 `[[hotspot]]`，填写 `bin` 和 `symbol`。可用 `forbid = ["overflow", "allocation", "reallocation"]` 追加限制。更改基线前先审查。[Sculta 实测报告](benchmarks.zh-CN.md)保留了两项无法下结论的检查。

## 工具链与证明复用

`cargo reins setup` 可以预览工具清单、安装命令和磁盘空间。`--level L0` 只看最小组合，`--codegen` 增加 LLVM 工具。确认后再加 `--apply`。WSL 需要单独配置。使用 Verus 时，通过 `--verus PATH_TO_CARGO_VERUS` 指定已审核的程序，确保 Rust、vstd 和求解器版本匹配。工具不会自动下载 Verus。

`cargo reins setup --rust 1.100.1 --run doctor` 只为这次子进程选用已安装的工具组合，不改默认编译器。依赖和工具链都已下载好时，可以设置 `CARGO_NET_OFFLINE=true` 离线运行。

默认每次都会重新证明。需要在本地复用时，把 `REINS_RECEIPTS` 指向项目外已存在、受权限保护的目录。先运行 `cargo reins verify --fresh`，保留编号目录里的 `report.json` 和日志。由你独立确认报告的 SHA-256，再运行下面的命令。

```sh
cargo reins verify --reuse-proof PATH_TO_REPORT_JSON --proof-sha256 APPROVED_SHA256
```

摘要无效时验收会被拒绝。只有原始 Kani 或 Verus 检查成功、日志完整，且输入、包、工具、工作区、构建环境、CLI 和离线依赖解析结果都匹配时才能复用。缓存未命中就重新证明。测试、覆盖率、变异测试和交付仍会执行。CI 不复用证明。依赖外部状态或可能变化的忽略文件时，请重新验证。
