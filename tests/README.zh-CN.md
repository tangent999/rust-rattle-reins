# 测试、回归和性能

[English](README.md)

- tests/local_acceptance.py 接收 cargo-reins 可执行文件路径，在临时项目中验证工作区、局部选择、英中输出、反例、报告和失败处理。
- cargo reins regression 运行 Release 回归，包括编解码和接口行为。
- cargo run --release --locked --bin throughput_bench 运行吞吐量和契约开销基准。保留原始输出，用 tests/compare_throughput.py 进行同机配对对比。
- cargo reins metrics 包含治理规则回归及吞吐量测试。完整交付仍应运行 cargo reins verify。

在安装了 cargo-mutants 和 util-linux 的 Linux 或 WSL 中构建 CLI 后，运行 `python3 tests/mutation_limits.py target/debug/cargo-reins`，检查真实内存分配失败、低分和双语报告重放。

运行 `python -B tests/performance.py CLI路径` 测试筛选与验收。用 `python tests/component_consumer.py CLI路径 新目录` 复测独立应用，加 `--registry` 可测试公开发行包。
