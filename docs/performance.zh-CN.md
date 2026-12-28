# 性能优化与环境复验

[English](performance.md) · [文档目录](README.zh-CN.md)

让 AI 在独立工作区准备候选版本，保留原版。先用完全相同的输入验证结果，再比较耗时。只运行可信的程序、计划和项目。可选命令依赖 Python 3.11 以上的标准库，L0 日常验收无需 Python。

## 给 Agent 的任务示例

> 只改导出模块。输出必须逐字节一致。原版、同算法保留检查版、证明版都要测。最多十个候选、筛选三十分钟，禁止新增并行，内存最多增加 10%，端到端耗时至少下降 5%。先交计划，再执行。保留原文件和复测命令，没有可靠收益就沿用原版。

先检查实际慢在哪里，按算法、数据布局、缓冲复用、分支、已证明操作的顺序考虑。只在用户同意后引入额外依赖或扩大范围。不要把保留输入用于调参。记录机器、编译器、构建选项、功能测试和测量原始数据。未通过证明的方案不得交付。

## 准备计划

在项目外建实验目录。放入原版和候选 Release 程序、两组不同的标准输入和对应的标准输出、用户批准的外部锁副本。路径相对计划文件解析，Windows 下程序名加 .exe。每次程序都在新空目录运行。下列文件名按实际替换。

```toml
build = "cargo build --release --locked"
input = "training.in"
expected = "training.out"
baseline = "approved.lock"
rounds = 11
warmup = 2
seconds = 1800
max_candidates = 10
strategies = ["buffer", "layout"]
threads = 1
min_gain_pct = 5
max_rss_growth_pct = 10
# 仅在 explore 时按需启用，填入完整 Git 提交号
# modules = ["src/export"]
# base_commit = "..."
[[workload]]
name = "holdout"
input = "reserved.in"
expected = "reserved.out"
[[candidate]]
name = "original"
program = "./before"
[[candidate]]
name = "buffer"
program = "./after"
workspace = "../candidate"
bin = "exporter"
strategy = "buffer"
```

普通测速用 `cargo reins bench plan.toml --out run.json`，对比用 `cargo reins compare run.json`。可以继续添加候选和名为 construction、reuse 的 workload。由程序用额外的 args 区分构造、重复调用和完整操作。时间始终包括启动和 I/O。顶层加入 `required = ["reuse"]` 可要求重复调用也达标。所有输入都要检查字节结果和已配置的内存限制。峰值只覆盖直接进程，Windows 使用工作集峰值，Unix 使用 wait4。中位数差异不超过双方中位绝对偏差之和的两倍时，结论为收益不确定。测速 JSON 第 3 版需要重新建立基线，跨次对照保留各自原版。

## 自动筛选与交付

1. 运行 `cargo reins explore plan.toml --seal`，检查计划、范围、策略、文件和输入，保存 pin。程序、计划、锁副本或样本变化后重新确认。不要自动认可变化。
2. 用 `cargo reins explore plan.toml --pin 已确认摘要 --out selection.json --require-gain`。按顺序预检所有输出，再交替运行原版与候选。端到端与独立 holdout 都要达到收益目标。策略白名单和线程声明受检查，Rayon、OpenMP、OpenBLAS 接收线程环境变量。任意程序的实际线程及算法仍需独立审核。设置 modules 和 base_commit 后检查相对提交的 Git 变化，忽略文件不在其中。
3. 预算只覆盖候选筛选。到时停止试验，保留完整的合格轮次。按节省比例排序，对入选者单独运行完整的新验收，不复用证明。核对外部基线和交付二进制摘要，失败则继续下一合格者。不会自动修改代码或合并版本。
4. 只有 `verified_candidate` 和匹配的 delivery 才代表产生了已验收候选。记录结果旁边的证据目录和每次淘汰原因。超时或缺失必要测量返回 2，基线无效或启用 --require-gain 后未达目标返回 1。没有收益就保留原版。性能不达标和功能不正确分别说明。

## 查看机器码

`cargo reins codegen 文件 符号 --require-no-direct-bounds --forbid allocation` 分析交付文件的指定函数，需要 LLVM 工具或 objdump。验收配置 reins-acceptance.toml 中的 [[hotspot]] 指定 bin 和 symbol，默认要求没有直接越界失败引用，可加 `forbid = ["overflow", "allocation", "reallocation"]`。发现禁止引用为失败，符号缺失、内联、不能解码或存在无法解析的调用可能为未知。必需项未知时验收未完成。仅描述本函数的直接引用，不能从中推断全程序无检查。除法、分支、向量寄存器、清零与格式化线索都需要实测确认。

## 切换工具组合和复用已批准证明

- `cargo reins doctor --lang zh` 看选用原因和实际版本。`cargo reins setup` 根据当前目录策略预览下载命令、磁盘估算、已复用工具与安装位置。获准才加 --apply。L0 无需证明工具，--codegen 增加 LLVM 工具。WSL 单独配置，Kani 在 Linux 环境就绪后再验收。Verus 使用已审核发行包，用 --verus 指向 cargo-verus，不自动下载安装。遇到不兼容先复原对应版本的 Rust、Verus 和 vstd。
- `cargo reins setup --rust 1.100.1 --run doctor` 只对本次子进程选用已安装的组合，不修改全局默认值。切回旧版时改回其固定版本。备齐依赖后可以设置 CARGO_NET_OFFLINE=true 离线复验。
- 默认每次重新证明。确需复用时，先把 REINS_RECEIPTS 设为已有的、受权限保护的项目外目录，运行 `cargo reins verify --fresh`。保存编号目录中的 report.json 和日志。由用户独立核准报告的 SHA-256，不能由 Agent 自行认可。摘要只能确认内容，不能证明来源。
- 同一环境运行 `cargo reins verify --reuse-proof 原报告路径 --proof-sha256 用户批准的摘要`。仅复用输入、包、依赖解析、环境、工具、构建选项一致且日志完整的原始 Kani 和 Verus 证据。摘要不匹配阻止验收，不满足复用条件就重新证明。测试、覆盖率、变异测试和交付照常运行。CI 不复用。构建依赖忽略文件、外部状态变化或权限无法隔离时必须重新验证。
