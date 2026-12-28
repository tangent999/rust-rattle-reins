# 本地交付

## 0.5.0 · 性能实验与证明复用

查看[操作指南](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/performance.zh-CN.md)。`bench` 记录原始样本和峰值内存。`explore` 在预算内筛选，再用保留输入和完整验收核对交付文件。`setup` 预览所需工具，`verify --fresh` 强制重新证明。

[English](README.md) · [行为规格和局部检查](templates/acceptance.zh-CN.md)

## 安装和范围

在自己的 Cargo 项目根目录使用 Rust 1.88 以上、Clippy、rustfmt 和 Git。用 cargo install cargo-reins --version 0.5.0 --locked 安装。Windows 通过 WSL 运行深度验证时，在 WSL 内也安装相同版本。无需 GitHub 远程仓库。运行 cargo reins doctor --lang zh 查看缺少的工具。setup 默认只预览，安装前征得同意。

新项目先运行 cargo reins init --dry-run。已有工作区可用 cargo reins init -p exporter -p geometry --dry-run。确认以后去掉 --dry-run。已经接入的项目保留原始基线、用户说明和测试，审核后再调整范围。仅需检查慢函数时用 init --module 路径 --dry-run 和 inspect --module 路径。局部结果不能替代整包验证。

## 验证在哪个环境运行

运行 `cargo reins doctor --lang zh` 查看各步骤的执行环境和工具。Windows 上的 `verify` 通过 WSL 运行 Kani。Windows GNU 版还会通过 WSL 运行覆盖率和变异测试。MSVC 版在设置了 `REINS_WSL` 时也会把这两步交给 WSL。请在两边安装相同版本的 CLI，升级后重新运行 `verify`。

Linux 和 WSL 需要 util-linux 提供的 `/usr/bin/prlimit`。Reins 根据可用内存选择 1 至 3 个并发任务，给每个 Cargo 测试程序设置 512 至 2048 MiB 的虚拟地址空间上限，原版测试也适用。此限制不覆盖编译器、整个虚拟机和 Windows 原生测试。请使用 Linux 本机目标，不设置自定义运行器。Rust 内存分配失败不计入捕获数，超时沿用原评分规则。

测试中断或分配失败导致无法判定是否达标时，返回「未完成」（退出码 2）。确定得分低于要求时，返回「不通过」（退出码 1）。两种情况都不会交付。用 `cargo reins report --lang zh` 查看上次结果，打开报告中的 `mutants.log` 查看详情。已经完成的证明会保留，等待执行的交付样例在 JSON 中标记为 `pending`。

## 规格和交付

先确定输入范围、误差、错误分支和代价限制。用 cargo reins spec --lang zh 检查编号、预期样例和缺口。由人审批基线及变更。批准后运行 cargo reins lock，核对锁并提交受保护项。

开发阶段执行 cargo reins check。最终运行 cargo reins verify --lang zh，再用 cargo reins report --lang zh 核对最近一次结果及产物。0 为通过，1 为失败，2 为未完成。默认输出英文，JSON 第 2 版的状态码使用英文。变更工具、输入、依赖或产物后需要重新验收。查看 target/reins/latest.json、success.json 和每次运行的日志目录。可将 REINS_RECEIPTS 指向项目外已有目录。独立复查时用受信安装路径和 --baseline 指定仓库外的已批准锁。同一用户权限不能提供强隔离。

## 测速和升级

使用 bench 和 compare 记录输入、结果、原始计时、波动和内存。codegen 只能提供指定函数的直接代码证据。格式化、分配、检查次数和应用延迟是不同指标。L3 内核只验证指定规格和假设。使用 cargo add reins-verus-kernel@0.5.0 前确认格式兼容。压缩格式仅供本库使用，批量查询保留重复值的首个位置。升级前保存旧实现及基线，不要擅自放宽承诺。
