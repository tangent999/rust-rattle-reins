# 版本说明

[English](CHANGELOG.md)

## 0.4.0

用 spec 审查要求、错误样例和提案，把交付结果、包级证明与业务要求关联起来。新的基线记录证明输入。用 inspect 定向测试模块及调用方。默认输出英文，--lang zh 启用中文摘要。JSON 第 2 版状态码统一为英文，旧 case 文件仍然可用。升级后需要重验。详见[迁移说明](docs/acceptance.zh-CN.md)。

## 0.3.1

首次发布可选的 reins-verus-kernel 库，改进 LZ 编码和批量查找。四路交错保持重复键的首个位置，保留生产构建中的必要检查。增加固定编码及尾部用例。[历史测速](docs/performance-0.3.1.zh-CN.md)

## 0.3.0

引入本地正式验收、整包选择、独立锁和交付文件报告。日常使用 check，交付时使用 verify。由人确认基线与范围变更。升级前请阅读[本地指南](docs/local.zh-CN.md)。
