# Reins 使用指南

[English](README.md) · [项目概览](../README.zh-CN.md)

| 要做的事 | 从这里开始 | 重点确认 |
|---|---|---|
| 接入项目 | [本地验收](local.zh-CN.md) | 选择了哪些包、需要哪些工具、谁批准基线 |
| 定义正确行为 | [验收样例](acceptance.zh-CN.md) | 正常输入、边界值、错误处理和出错后保持不变的内容 |
| 优化一个慢函数 | [模块检查](acceptance.zh-CN.md) | 函数属于哪个包、哪些调用方需要回归 |
| 比较多个方案 | [性能实验](performance.zh-CN.md) | 精确输出、配对试验、峰值内存和预算 |
| 阅读实测结果 | [基准报告](benchmarks.zh-CN.md) | 对照实现、原始数据、回退和不确定性 |
| 判断验收能保证什么 | [信任边界](../THREAT_MODEL.zh-CN.md) | 证明的输入范围、可信依赖和人工复核项 |

## 组件和维护

- [验收工具](../crates/cargo-reins/README.zh-CN.md) · [契约](../crates/reins-contracts/README.zh-CN.md) · [可信操作](../crates/reins-proved-ops/README.zh-CN.md) · [已验证内核](../crates/reins-verus-kernel/README.zh-CN.md)
- [测试命令](../tests/README.zh-CN.md) · [发布说明](../CHANGELOG.zh-CN.md) · [历史内核测试](performance-0.3.1.zh-CN.md)

## 给 AI 的任务示例

项目的 [Agent 约定](../AGENTS.md)和[技能文件](../skills/rust-rattle-reins/SKILL.md)统一使用英文。验收标准由你保管。在已有基线的项目中，可以直接这样提出要求。

> 只优化导出模块。保持公开接口、错误行为和输出字节不变，回归实际调用方。用我提供的输入和另一组独立样本对比 Release 程序。峰值内存增加超过 10% 的方案淘汰。用我的外部基线重新执行完整验收。交付可执行文件的准确路径、报告、原始测速数据和失败记录。收益不确定就保留原版。
