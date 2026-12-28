# Reins 中文文档

[English](README.md) · [项目首页](../README.zh-CN.md) · [快速上手](../README.zh-CN.md#快速上手)

## 按任务查找

| 我想做什么 | 从哪看起 | 做完能得到什么 |
|---|---|---|
| 给 AI 布置具体任务 | [提示词模板](../README.zh-CN.md#给-ai-的提示词模板) | 一段能直接复制的优化、验收、开发或审查指令 |
| 不动现有代码，先试一次 | [跑通示例项目](../README.zh-CN.md#快速上手) | 一次验收通过，一次能复现的输出错误 |
| 把 Reins 接入已有工作区 | [本地接入](local.zh-CN.md) | 确认哪些包要验收、需要哪些工具、基线放在哪里 |
| 只排查一个慢函数 | [检查模块和调用方](acceptance.zh-CN.md#检查模块和调用方) | 相关代码的位置和指定测试的结果 |
| 让 AI 明白哪些行为不能改 | [编写验收用例](acceptance.zh-CN.md) | 一条能发现部分输出或文件损坏的用例 |
| 判断优化是否值得保留 | [性能优化指南](performance.zh-CN.md) | 有内存上限和独立验证样本的性能对比 |
| 复核首页的性能数据 | [Sculta 和内核实测](benchmarks.zh-CN.md) | 每轮数据、对照条件和复现步骤 |
| 判断一次验收能说明什么 | [可信边界](../THREAT_MODEL.zh-CN.md) | 哪些结论有证据、哪些假设仍需人工确认 |

## 我需要安装哪些包？

验收自己的项目，先装 [`cargo-reins`](../crates/cargo-reins/README.zh-CN.md) 就够了。下面的库按需引入。如果你只想用现成的高性能函数，也可以单独引入内核库。

| 包 | 用途 |
|---|---|
| [`reins-contracts`](../crates/reins-contracts/README.zh-CN.md) | 为 Kani 编写函数的前置条件、后置条件和循环不变量 |
| [`reins-verus-kernel`](../crates/reins-verus-kernel/README.zh-CN.md) | 在普通 Rust 项目中使用编解码、批量查找、间接查表、稀疏矩阵和十进制输出函数 |
| [`reins-proved-ops`](../crates/reins-proved-ops/README.zh-CN.md) | 自己编写 L3 内核时，使用带 Verus 规格的底层操作 |

## 想看完整代码？

- **了解有界证明。** 对照阅读[参考编解码器](../crates/reins-demo/src/spec_oracle.rs)、[优化实现](../crates/reins-demo/src/fast_codec.rs)和 [Kani 验证入口](../crates/reins-demo/tests/kani_proofs.rs)。先看输入长度，再判断证明覆盖了哪些情况。
- **了解演绎证明。** 对照[编解码规格](../crates/reins-verus-kernel/src/spec_codec.rs)和[编码器实现](../crates/reins-verus-kernel/src/encode_kernel.rs)，再看[验收文件](../reins-acceptance.toml)如何把一条需求关联到具体证明。
- **了解应用验收。** 运行[测试套件](../tests/README.zh-CN.md)，观察十进制导出工具和独立应用如何处理正常输入和错误输入。

[Agent 工作约定（英文）](../AGENTS.md) · [Agent 技能（英文）](../skills/rust-rattle-reins/SKILL.md) · [发布说明](../CHANGELOG.zh-CN.md) · [历史测试记录](performance-0.3.1.zh-CN.md)
