# 运行 Reins 测试

[English](README.md) · [文档导航](../docs/README.zh-CN.md) · [实测数据](../docs/benchmarks.zh-CN.md)

在有 Git 历史的仓库根目录执行。仓库中的 Cargo 别名会调用本地源码构建的验收工具。先准备 Rust、Clippy 和 rustfmt。

```sh
cargo test --locked -p cargo-reins
cargo reins regression
cargo reins metrics
cargo reins verify --fresh
```

| 测试 | 检查内容 |
|---|---|
| [回归测试](regression/) | CLI 行为、内置 Agent 模板、契约和库之间的兼容性 |
| [量化测试](metrics/) | 干净对照、36 个预设违规样例、11 轮 Release 内核测试的中位数 |
| 完整验收 | 本工作区要求的构建、测试、覆盖率、变异测试、Kani 和 Verus |

违规样例表中的 Reins 列来自实际运行。Cargo 和 Clippy 列是示意说明。拦住全部样例仍不能证明可以防住任意改动。

## 从其他项目调用 CLI

使用 Python 3.11 以上。将 `CLI` 替换为待测程序的绝对路径，`NEW_DIR` 替换为全新目录。测试本地构建时先执行 `cargo build --locked -p cargo-reins`。Windows 路径记得加 `.exe`。

```sh
python -B tests/local_acceptance.py CLI
python -B tests/performance.py CLI
python -B tests/component_consumer.py CLI NEW_DIR --registry
```

以上测试覆盖模块选择、双语报告、英文 Agent 文件、性能候选筛选，以及独立应用使用已发布的内核。去掉 `--registry` 可用缓存的依赖测试本地内核。Linux 或 WSL 安装 cargo-mutants 和 util-linux 后，可运行 `python3 -B tests/mutation_limits.py CLI`，检查内存分配失败、低分判定和报告回放。

工具选择见[本地验收](../docs/local.zh-CN.md)，应用性能测试见 [Sculta 复现步骤](../docs/benchmarks.zh-CN.md)。
