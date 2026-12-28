# 验收前如何检查一次改动

[English](acceptance.md)

在项目根目录使用 Reins 0.4.0。以下命令可在本地运行，不需要 GitHub。

## 从一段慢代码开始

```sh
cargo reins init --module src/export --dry-run --lang zh
cargo reins inspect --module src/export --test-filter exports --caller ui --lang zh
```

也可指定单个 Rust 文件。预览列出所属包、源码、可能的调用方及未解析文件。名称匹配可能将同名函数算进来，也可能漏掉宏、动态分发或别名。预览不改治理范围或锁。

局部审计只检查所选源码，默认运行所属包的测试。指定过滤词后至少要真正执行一个匹配测试。可多次传入 `--caller 包名`，通过现有接口运行调用包的完整测试目标。没有过滤词且所属包缺少测试时会显示零，请核对数量。局部检查不能授予整包等级。

若要提取 L3 内核，先确认迁移边界，保留旧接口和入口。用相同样本分别调用新旧路径，比较结果与错误，分开测构造成本和重复调用。验收前保留原实现，必要时切回旧路径。暂不提取也能继续用局部检查。

## 写一页看得懂的要求

优化前先确认输入、结果、错误、误差、内存和时间要求。下面以输出单个数字的 `exporter` 为例。将内容保存到 `reins-acceptance.toml`，按实际需求调整。


```toml
[[requirement]]
id = "DEC"
title = "Signed decimal"
inputs = "The argument -7"
errors = "No invalid input claim"
tolerance = "Exact bytes with LF"
resources = "No allocation claim"
performance = "One invocation under 5 seconds"
cases = ["negative"]
oracle = "Reviewed output bytes"

[requirement.zh]
title = "有符号十进制数"
inputs = "参数 -7"
errors = "未约定非法输入行为"
tolerance = "逐字节相同，末尾一个 LF"
resources = "未约定分配次数"
performance = "单次执行不超过 5 秒"

[[case]]
id = "negative"
requirement = "Print minus seven"
bin = "exporter"
args = ["-7"]
stdout = "-7\n"
max_ms = 5000

[[counterexample]]
id = "lost-sign"
case = "negative"
stdout = "7\n"
```

可选的中文段落紧跟要求，提供六个文本字段及可选的 proof_scope。描述文字表达意图，实际执行范围取决于关联样例和验证工具。oracle 只是参考说明，不能执行命令。文字里允许误差不会启用近似比较，文件和输出仍逐字节检查。文件保护案例使用相对参数 `output.txt`、初始内容 `file_before`、预期内容 `file_after` 和预期退出码 `exit`，默认退出码为 0。声明 `stderr` 后核对错误输出。限时 `max_ms` 包含进程启动和轮询开销，单次测量不能代替多轮性能测试。

反例把一个样例的部分观察值替换为预置错误值。其余通道保持预期值。如果错误只发生在未检查的通道，属于漏检，预览和验收会失败并列出相关要求编号。它只测试样例的判定规则，不能保证发现任意实现错误。

## 比较提案和正式交付

```sh
cargo reins spec --lang zh
cargo reins spec --proposal candidate.toml --lang zh
cargo reins spec --json --lang zh
cargo reins verify --lang zh
cargo reins report --lang zh
```

提案是一份完整候选文件。工具只展示新旧差异，原文件继续生效。重点看是否删除案例、缩小输入范围、放宽误差或弱化错误处理。静态提示不能代替证明。预览不启动证明器。用 JSON 找到契约编号，在要求中设置完整的 `proof` 和人工核对的 `proof_scope`，注明输入范围、前提和展开界限。关联证据结合目标清单与所属包的实际证明结果，仍需确认文字与数学规格是否一致。

没有关联证据的要求会阻止正式验收。旧版只有 case 的配置仍可使用。新的锁需由人确认。`[contract_inputs]` 追踪 L2 函数签名、契约和验证入口，以及 L3 公开签名和解析到的规格条款。旧锁没有这一段时无法检查这些变化。使用证明关联前先完成基线审核，不要为消除失败而重建锁。

查看 `requirements[].evidence` 和 `gaps`。第 2 版 JSON 使用 `passed`、`failed`、`incomplete` 和 `diagnostic`，读取旧状态文字的脚本需要迁移。默认英文，加 `--lang zh` 显示中文摘要。机器字段、用户数据、编译器和证明器原始日志保留原语言。升级后重新验收，不能把旧报告当作本次证据。
