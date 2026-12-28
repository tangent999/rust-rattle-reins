# 使用 Reins 治理 Rust 项目

[English](SKILL.md) · [本地交付](references/local-delivery.zh-CN.md) · [规格与局部检查](references/acceptance.zh-CN.md)

测速、精调、环境切换或复验请先读[操作指南](references/performance.zh-CN.md)。禁止自行批准证明摘要。

1. 阅读项目的 AGENTS.md。区分全项目、已选包和仅预览的模块。不要覆盖用户文档。
2. 先定义参考行为以及失败案例，固定输入和错误结果。已有规格冲突时报告差异。通过 spec --proposal 比较候选，不代替用户批准。
3. L0 处理安全编译、审计和测试。L1 加参考对比、覆盖率与变异。L2 为公开函数提供契约及有界验证。L3 验证内核规格和类型不变量。使用 L3 受控原语需额外核对可信边界。
4. 开发时运行 cargo reins check，按需查看各项日志。交付时执行 cargo reins verify 和 cargo reins report。缺少证据时禁止宣布成功。
5. 优化前后记录同一输入的实测值。没有稳定收益时保留原实现。公开约束和生产环境的必要检查必须保留。

[等级配置](references/l0-l3-setup-and-zero-check.zh-CN.md) · [优化流程](references/workflow.zh-CN.md) · [常见编译错误](references/lint-cheatsheet.zh-CN.md)
