# 版本说明

[English](CHANGELOG.md)

## 0.5.0

CLI 和内核更新至 0.5.0。支持保留输入、预算筛选、交付文件核对、热点检查、隔离工具组合及用户核准的证明复用。内核新增 `append_decimal_line` 和 `append_bounded`，固定验证依赖。测速结果改为第 3 版，请重新建立基线。详见[操作指南](docs/performance.zh-CN.md)。

## 0.4.1

- 请同步升级 Windows 和 WSL 的 CLI。库版本保持 0.4.0。运行 `cargo reins doctor --lang zh` 查看每一步的执行环境。
- 通过 util-linux 限制 Linux 和 WSL 变异测试进程的地址空间，分配失败不计入捕获数。验收门槛和超时计分规则不变。
- 区分运行中断（退出码 2）与得分不达标（退出码 1）。保留成功的证明记录，单独提示尚未执行的交付样例。

## 0.4.0

用 spec 审查要求、错误样例和提案，把交付结果、包级证明与业务要求关联起来。新的基线记录证明输入。用 inspect 定向测试模块及调用方。默认输出英文，--lang zh 启用中文摘要。JSON 第 2 版状态码统一为英文，旧 case 文件仍然可用。升级后需要重验。详见[迁移说明](docs/acceptance.zh-CN.md)。

## 0.3.1

首次发布可选的 reins-verus-kernel 库，改进 LZ 编码和批量查找。四路交错保持重复键的首个位置，保留生产构建中的必要检查。增加固定编码及尾部用例。[历史测速](docs/performance-0.3.1.zh-CN.md)

## 0.3.0

引入本地正式验收、整包选择、独立锁和交付文件报告。日常使用 check，交付时使用 verify。由人确认基线与范围变更。升级前请阅读[本地指南](docs/local.zh-CN.md)。
