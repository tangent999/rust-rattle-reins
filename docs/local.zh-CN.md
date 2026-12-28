# 在已有 Rust 项目中接入 Reins

[English](local.md) · [文档导航](README.zh-CN.md) · [先用新项目试一遍](../README.zh-CN.md#快速上手)

从项目根目录开始，也就是根 `Cargo.toml` 所在的目录。最好先把手头的修改提交或暂存，方便辨认初始化改了哪些文件。项目已经有 `.reins.toml` 和 `reins.lock` 时，先运行 `cargo reins doctor --lang zh`，然后直接看[验收一次改动](#验收一次改动)。

## 安装命令行工具

```sh
rustup component add clippy rustfmt
cargo install cargo-reins --locked
cargo reins --version
```

需要 Git 和 Rust 1.88 或更高版本。已经装好 Clippy 和 rustfmt 可以跳过第一行。请在自己的项目中使用安装好的 CLI。Reins 源码仓库设置了 [Cargo 别名](../.cargo/config.toml)，会直接运行仓库中的源码。

## 选定范围

| 你打算从哪里开始 | 预览命令 | 作用 |
|---|---|---|
| 整个工作区 | `cargo reins init --dry-run` | 查看将要添加的文件和编译限制 |
| 两个包 | `cargo reins init -p exporter -p parser --dry-run` | 只把指定的包纳入验收 |
| 一个模块 | `cargo reins init --module src/export --dry-run` | 查看模块属于哪个包、哪些地方可能调用它，不改项目策略 |

前两种方式确认预览后，去掉 `--dry-run` 再执行一次。只看模块时，接下来用 [`inspect`](acceptance.zh-CN.md#检查模块和调用方)。用 `git status --short` 查看新增文件，用 `git diff` 查看已有文件的变化。项目已配置 lint 时，注意哪些规则需要手动合并。即使终端使用 `--lang zh`，生成的 Agent 指引也统一为英文。

## 从够用的等级开始

新接入的包默认使用 L0。准备好测试或证明代码后，再按需向 `.reins.toml` 添加 `[levels]`。下例假设三个包都在验收范围内，包名应与各自 `Cargo.toml` 中的 `name` 一致。

```toml
[levels]
exporter = "L1"
parser = "L2"
geometry = "L3"
```

| 等级 | 项目要准备什么 | 额外工具 |
|---|---|---|
| L0 | 修复编译、lint 和测试报错 | 无 |
| L1 | 覆盖正常流程和错误处理，检查测试能否发现故意引入的错误 | `llvm-tools-preview`、`cargo-llvm-cov` 和 `cargo-mutants` |
| L2 | 给公开函数编写契约，配上对应的验证入口 | L1 工具和 Kani |
| L3 | 在 `verus!` 内编写实现和规格 | 覆盖率工具，以及相互兼容的 Verus、Rust、vstd 和求解器 |

变异测试默认针对 L1 和 L2 包。只有在 L3 包也维护 Kani 验证入口时，才需要开启 `[l3].also_require_kani`。可参考[本仓库的实际配置](../.reins.toml)。

运行 `cargo reins doctor --lang zh` 查看本次具体要跑哪些检查。装有 Python 3.11 或更高版本时，还可以用 `cargo reins setup` 预览工具清单、磁盘空间和安装命令，确认后再加 `--apply`。Verus 版本匹配和离线使用见[工具链配置](performance.zh-CN.md#工具链与证明复用)。

在 Windows 上，Kani 通过 WSL 执行，两边需要安装相同版本的 CLI。Windows GNU 工具链还会通过 WSL 运行覆盖率和变异测试。使用 MSVC 时，可设置 `REINS_WSL=1` 让这两项也走 WSL。以 `doctor` 显示的执行平台为准。

## 首次确认基线

1. 把关键行为写成[验收用例](acceptance.zh-CN.md)，检查包范围、规则、参考实现和测试。
2. 由你或你明确授权的人运行 `cargo reins lock`。检查生成的 `reins.lock`，和认可的文件一起提交。`Cargo.lock` 记录依赖版本，`reins.lock` 记录受保护的输入和测试、证明清单。
3. 需要独立验收时，把 `reins.lock` 另存到项目外，确保 AI 没有写权限。仅仅复制到同一账号可写的另一目录，仍然可能被一起改掉。

## 验收一次改动

```sh
cargo reins check
cargo reins verify --fresh --baseline ../approved/reins.lock --lang zh
cargo reins report --lang zh
```

把示例路径换成你批准的锁文件副本。本地试用也可以直接运行 `cargo reins verify --lang zh`，默认使用项目里的锁。开发过程中用 `check` 快速检查。交付前用 `verify` 跑完对应等级的检查，构建 Release 产物并执行已配置的验收用例。`report` 可以回看最近一次结果，检查它是否仍然有效。

| 退出码 | 含义 | 接下来怎么做 |
|---|---|---|
| 0 | 选定范围内的检查通过 | 确认没有漏掉需要的包，核对程序路径和哈希 |
| 1 | 有要求未满足 | 看失败用例或日志。实现有误就修代码，有意变更需求则单独审核 |
| 2 | 缺少足够的证据 | 处理缺工具、超时、必要检查结果未知或报告过期等问题，再运行一次 |

脚本调用时加 `--json`。把带编号的报告目录和对应产物一起保存。源码、基线或可执行文件变了，就重新验收。最近一次验收失败时，之前的成功记录不能用于交付。

**遇到锁文件不匹配时**，先对照已批准的提交查看哪些受保护文件变了。确实需要调整规则时，先审查变更，再批准新基线。详见[可信边界](../THREAT_MODEL.zh-CN.md)。
