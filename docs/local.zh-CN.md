# 本地验收使用指南

## 0.4.0 验收规格和局部检查

默认输出英文。加 `--lang zh` 查看中文摘要。用 `cargo reins spec --lang zh` 阅读规格，用 `cargo reins spec --proposal candidate.toml --lang zh` 比较候选文件。先运行 `cargo reins init --module src/export --dry-run --lang zh` 预览，再用 `cargo reins inspect --module src/export --test-filter exports --caller ui --lang zh` 检查目标和调用方。局部结果不能代替正式验收。

[双语示例与升级说明](acceptance.zh-CN.md) · [English](acceptance.md)。JSON 第 2 版状态字段使用 `passed`、`failed`、`incomplete`、`diagnostic`。升级后重新验收。

## 用 Cargo 安装 0.4.1

准备本地 Git 仓库、Rust 1.88 或更高版本、Clippy 和 rustfmt。只用 L0 无需安装 Python、证明工具或配置 GitHub。请在自己的项目目录执行，Reins 源码仓库有指向开发版的 Cargo 别名。

```sh
cargo install cargo-reins --version 0.4.1 --locked
cargo reins --version
```

首次接入请看下方“给其他项目接入”。Windows 需要通过 WSL 执行 Kani 等检查时，请在 WSL 内也执行相同的安装命令。Cargo 安装的命令已内嵌辅助脚本和 Agent 模板，无需单独下载 exe、cmd 或源码。L1 以上根据 doctor 的结果准备外部工具。

## 验证在哪个环境运行

运行 `cargo reins doctor --lang zh` 查看各步骤的执行环境和工具。Windows 上的 `verify` 通过 WSL 运行 Kani。Windows GNU 版还会通过 WSL 运行覆盖率和变异测试。MSVC 版在设置了 `REINS_WSL` 时也会把这两步交给 WSL。请在两边安装相同版本的 CLI，升级后重新运行 `verify`。

Linux 和 WSL 需要 util-linux 提供的 `/usr/bin/prlimit`。Reins 根据可用内存选择 1 至 3 个并发任务，给每个 Cargo 测试程序设置 512 至 2048 MiB 的虚拟地址空间上限，原版测试也适用。此限制不覆盖编译器、整个虚拟机和 Windows 原生测试。请使用 Linux 本机目标，不设置自定义运行器。Rust 内存分配失败不计入捕获数，超时沿用原评分规则。

测试中断或分配失败导致无法判定是否达标时，返回「未完成」（退出码 2）。确定得分低于要求时，返回「不通过」（退出码 1）。两种情况都不会交付。用 `cargo reins report --lang zh` 查看上次结果，打开报告中的 `mutants.log` 查看详情。已经完成的证明会保留，等待执行的交付样例在 JSON 中标记为 `pending`。

## 从 0.3.0 升级和使用优化内核

用上面的安装命令升级 CLI。只升级 CLI 不会改变应用的算法。要在目标包使用本次的性能优化，请在目标包目录运行：

```sh
cargo add reins-verus-kernel@0.4.0
```

在工作区根目录也可追加 `-p 目标包名`。先审阅 Cargo.toml、Cargo.lock 的依赖变化。保留测试和原有基线，待人批准后再更新锁。

- **批量查找**　用 `VerifiedSortedVec::new` 对已排序数组做一次校验，处理返回的 Option 并复用对象。调用 `batch_lower_bound_zero_check`，得到每条查询的第一个大于等于目标的位置。未找到时返回数组长度。四路交错在一个线程内完成。
- **压缩**　`encode_zero_check` 用额外 1 KiB 的栈空间过滤不可能匹配的前缀。只适用于 Reins 的 LZ 字节格式。用 `decode_zero_check` 解码时设置输出上限。历史函数名不保证消除全部运行时检查。

[可运行示例](../crates/reins-verus-kernel/README.md) · [测速与兼容性](../docs/performance-0.3.1.md)

消费已编译的库无需本地安装 Verus。内核的证明范围不包括应用调用方。先按真实输入测量端到端成本，包括一次性构造开销，再选择是否采用。

## 从 0.2.x 升级

1. 在目标项目外运行上述安装命令，确认 `cargo reins --version` 输出 0.4.0。进入原项目执行 `cargo reins doctor`，核对包、等级和工具。
2. 保留已有配置和 Agent 文件，手动对照[新版 Agent 指南](../skills/rust-rattle-reins/references/local-delivery.md)。开发循环改用 `cargo reins check`。旧版 verify 只完成开发检查。
3. 检查 Cargo.lock、可选的 reins-acceptance.toml 和受保护文件。若使用底层库，升级前移除对 proved_unreachable 的调用并处理不可达分支。按需更新依赖版本，复测 Release 性能。
4. 确认原有测试和证明入口完整。由人批准基线变更，运行 `cargo reins lock`，对照差异并提交。随后执行完整验收。保留原提交和旧锁以便复查。

## 我只想看看结果

在已经初始化、有本地 Git 记录的项目根目录运行。

```sh
cargo reins doctor
cargo reins check
cargo reins verify
cargo reins report
```

- **doctor** 展示项目实际需要的工具。仅 L0 无需 Kani、Verus、Python 或 WSL。
- **check** 用于开发过程。静态审计、格式、编译与测试成功仅表示可以继续验收。
- **verify** 自动追加 Release 回归、按等级所需的深度工具和最终交付案例。失败时停止。返回值 0 表示通过，1 表示失败，2 表示未完成。检查结果前请先确认范围。
- **report** 重新检查文件摘要。默认记录在 `target/reins`，latest.json 是最近一次尝试，success.json 保留最近成功记录。各次验收有独立子目录和日志。产物、输入、验收工具、已记录的构建选项、外置基线或检测到的工具版本变化后重验。report 也会探测工具，需要使用与 verify 相同的环境。未能启动、参数错误或项目配置损坏时以本次命令退出状态为准。
- doctor、verify、report 可加 `--json`。需要独立保存记录时把环境变量 `REINS_RECEIPTS` 指向已创建的项目外目录。

## 给其他项目接入

安装一次 CLI 后即可在不同项目使用。目标项目先本地提交或备份。远程和 GitHub Actions 均为可选。

```sh
# 新项目
cargo reins init --dry-run
cargo reins init

# 已有工作区只选择两个包，在未初始化的项目中替代上面两条命令
cargo reins init -p exporter -p geometry --dry-run
cargo reins init -p exporter -p geometry

# 只想先看看某段代码
cargo reins init --module src/export --dry-run
cargo reins inspect --module src/export
```

预览后检查根配置和选中包是否已设置严格 lint。现有冲突规则须人工合并。初始化不会覆盖已有模板，除非显式要求覆盖。检查现有 AGENTS.md 是否引用了新指引。inspect 对指定源码做静态分析并跑所属包测试，完整等级以包为单位。

已初始化项目在 .reins.toml **最上方**写入以下设置替代重新 init。不要与 scan_dirs 混用。省略 scope 时默认全工作区。

```toml
scope = { mode = "packages", include = ["exporter", "geometry"] }

[levels]
exporter = "L1"
geometry = "L3"
```

未配置等级的选中包按 L0 处理。范围外依赖仍须能编译。共享的清单、Cargo.lock、构建脚本和规格等依然受完整性检查。原应用调用方回归需要将测试放入选中包或明确选择集成测试包。

由人确认范围、规格、验收案例和公开契约后再运行 `cargo reins lock` 并审核差异，提交受保护文件及锁。旧锁迁移也走同一流程。不要自动刷新基线来修复失败。

## 各等级做到哪一步

| 等级 | verify 执行内容 |
|---|---|
| L0 | 完整性审计、格式、Clippy、测试、清单、Release 回归和构建 |
| L1 | 增加覆盖率、变异测试和项目提供的功能测试 |
| L2 | 增加 Kani。证明范围由每个入口的输入域及展开限制决定 |
| L3 | 覆盖率、Verus 严格证明、项目测试。常规变异工具不处理 Verus 宏，按配置决定是否叠加 Kani |

L3+ 沿用 L3 配置。原语在 Release 也保留安全前提检查。名字中的 zero_check 只代表历史实现名称。是否消除检查需要看目标机器码。可信原语的内部实现、第三方依赖及操作系统不在内核证明内。

## 让业务要求可执行

参考仓库根目录的 [reins-acceptance.toml](../reins-acceptance.toml)。在自己的项目根目录为每条命令行行为建立一个带中文要求的案例。verify 使用复制后的最终二进制运行，按字节比较 stdout，检查退出码，还可核对 stderr。要验证输出文件，在参数里把输出指向当前案例目录下的 output.txt，file_after 指定期望的 UTF-8 文本。可选的 file_before 指定运行前写入的内容。两者相同时可以检查失败时原文件是否保留。每个案例默认 30 秒，可设置正整数 timeout_seconds。超时停止直接子进程并报未完成，不提供操作系统级进程树隔离。库项目通过测试消费者和库文件摘要追踪。没有提供案例的程序只获得构建和包测试证据。

本仓库可运行 `cargo run --release -p reins-metrics --bin decimal_export -- -123 0 42`。每行一个数字。在数字前加 `--output 新文件.txt` 可输出到文件，成功时会覆盖同名文件。传入 `12 oops` 时应失败且标准输出为空。已证明的是整数追加函数与十进制规格相符，解析、文件和命令行行为由测试覆盖。

## 工具与平台

- `cargo reins setup --level L2` 预览指定版本的安装命令。仅在你确认后添加 `--apply`。使用 Python 3.11+。不修改全局默认工具链。按输出将工具目录临时加入 PATH。Kani 在 Linux 或 WSL 另执行 `cargo kani setup`。
- Windows 推荐 MSVC。Kani 走 WSL。GNU 也把覆盖率和变异测试交给 WSL。MSVC 可用 `REINS_WSL=1` 选择相同路径。WSL 需 Python 3.11+、对应 Cargo 插件和 Rust 组件。在其他项目使用时还要在 WSL 安装同版 cargo-reins 到 ~/.cargo/bin。两边工具链可不同，证明范围按报告中的实际平台理解。
- Windows 若工作区打了低完整性标签，建议将 CARGO_TARGET_DIR 指向当前用户单独的构建目录并在会话中选择已安装的 MSVC 工具链。不要更改系统权限。Verus 通过 CARGO_VERUS、PATH 或本仓库的 target/tools/verus 发现。此版本按 Rust 1.100.1 和 Verus 0.2026.12.20.7c69201 验证。
- WSL 校验 Git 已跟踪和非忽略、未提交文件的摘要，复制到临时目录执行所选检查。不要让构建依赖忽略的输入、仓库外路径或符号链接。验收过程中保持工作区不变。
- 本地权限边界由操作系统控制。重要交付从可信安装位置直接运行 `cargo-reins verify --baseline 项目外已认可的锁文件路径`。基线副本、外置报告和项目在同一账号下仍可被修改。需要更强保证时在独立受限账户或受保护流水线复核。运行项目或测速前确认信任其构建脚本、测试和候选程序。

## 性能与 Agent

详见 [Agent 工作流程与基准计划示例](../skills/rust-rattle-reins/references/local-delivery.md)。bench、compare 和 codegen 需要 Python 3.11+。只对已批准的候选程序进行有限轮数的比较，不会自行编写代码、切换分支或覆盖原版。计时包括进程启动和 I/O。内存上限比较使用 Linux GNU time。没有内存测量时不得宣称内存达标。

机器码分析使用 llvm-objdump 或 objdump。函数被内联、符号缺失或存在无法判断的调用时结果为 unknown。启用强制检查需在已有验收案例的文件里添加 `[[hotspot]]`、`bin` 和 `symbol` 两项。只检查目标函数的直接越界失败引用，不对间接路径作完整机器码证明。
