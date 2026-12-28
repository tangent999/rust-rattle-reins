# Sculta 与 Reins 实测报告

[English](benchmarks.md) · [文档导航](README.zh-CN.md) · [测试数据](data/)

**怎么选？** 经常导出大型 OBJ 且内存充足，可以试用缓冲输出实现。单个任务内存受限时，建议先试上游 fat LTO。小输入的差距可能比启动一次进程的耗时还小。要求文件可靠落盘时，需要单独测同步耗时。

## 如何复算首页的数据

[中文首页](../README.zh-CN.md#真实项目--sculta-三维建模与-obj-导出)里的命令行、装配体和长方体数据来自一次独立复测。计时前，我们核对了每个平台上 6 个命令行程序的 SHA-256，均与首次测试记录一致。下文保留首次测试的数据。例如，WSL2 上用 `sculta-reins` 导出 10 个大型零件，耗时的变异系数[首次为 93.92%](data/wsl/ultra_complex.json)，复测为 1.87%。两处代码改动的前后对照和 10.15 GiB 大文件测试各自独立，首页和本文引用的是同一批记录。

下载 [Windows 逐轮数据](data/windows/sculta-repeat.csv)或 [WSL2 逐轮数据](data/wsl/sculta-repeat.csv)。耗时单位为毫秒，计算时只比较同一平台的结果。

- `whole_assembly` 每行已经是整轮总耗时，按程序分别取中位数。变异系数为样本标准差除以平均值。
- `core22` 和 `horology` 先按用例取中位数，再求和。`stress` 逐项列出中位数。计算加速比时，用对照组耗时除以待测组耗时，最后再四舍五入。
- `box` 按用例比较 `box_reference_ms` 和 `sculta_reins_ms`。不适用的列留空。
- [网格清单](data/sculta-meshes.csv)列出了 10 个大型零件、12 个腕表零件和 7 组高密度钟表网格的完整哈希。每个有 *n* 个顶点的面按 *n* − 2 个三角形折算。命令行逐轮数据只列出哈希前缀。

## 对照条件

同一台 Intel Core Ultra 7 270K Plus。Windows 11 使用 x86-64 GNU Rust 1.100.1，WSL2 Linux 使用 x86-64 GNU Rust 1.101.0。Sculta 测试程序指定逻辑 CPU 2。部分测试时主机还在执行其他任务。请在同一行内比较，这些数字仅代表本机观察。

- [上游 Sculta ed00cbd](https://github.com/ShuaixinHuang/sculta-rattle/tree/ed00cbd2ae5e921eb0c152c94020c62ef10b4f7d) 提供原始 Rust 代码、钟表配置和输入用例。去掉方言头，沿用上游脚本的源码拼接边界。两套程序分别用 `rustc --edition=2021 -D warnings -O` 编译，再用 `-C opt-level=3 -C lto=fat -C codegen-units=1` 替换 `-O` 做第二组对照。
- [Sculta Reins e97b68d](https://github.com/tangent999/sculta-reins/tree/e97b68d8214f6e05f29239048e4ff4fd715412c3) 采用 `cargo build --locked --release --bins`，优化参数与第二组一致。实现、依赖和构建系统均有差异，不能把全部收益归因于证明或某个优化。
- 用 [Reins 0.5.0](https://github.com/tangent999/rust-rattle-reins/tree/v0.5.0) 和外部基线重新验收 Sculta。[Windows 两个程序的哈希](data/windows/binaries.json)与[验收记录](data/windows/sculta-verification.json)一致。[Linux 程序](data/wsl/binaries.json)单独编译用于测速。结果不保证跨平台字节相同，本机也没有隔离同一用户的写权限。

## 先核对行为

两个环境均通过 22 个官方用例、44 个兼容性检查和 7 个钟表用例。兼容性检查包含退出码、标准输出和错误输出。原脚本标题固定写了 36，实际计数为 44/44。在同一个平台上，三组程序对相同计时用例给出了相同的输出。文件导出也比对了 SHA-256。

| 包 | 行覆盖率 / 区域覆盖率 | 变异得分 | 验证结果 |
|---|---:|---:|---|
| sculta-reins · L1 | 91.5% / 84.1% | 94.1% | 通过 3 个应用验收用例 |
| sculta-parse · L2 | 96.8% / 96.8% | 82.8% | Kani 通过 13 个验证入口 |
| sculta-kernel · L3 | 96.4% / 96.1% | 不在变异测试范围 | Verus 通过 157 项检查 |

应用验收检查面顺序和坐标、拒绝超大网格时不能产生残缺输出，以及拒绝非整数槽数。应用变异测试捕获 839 项，漏检 52 项，超时、分配失败、不可编译各 1 项。解析器捕获 206 项，漏检 43 项，超时、不可编译各 1 项。两者都达到 80% 的门槛，仍有漏检。

对 `append_rail_faces` 和 `append_closed_grid_faces` 的可选机器码检查均因控制流跳转无法解析而返回未知，无法断言边界检查已经消失。

## 单独衡量两处改动

[配对测试](data/windows/paired.json)对比 [525f4a1](https://github.com/tangent999/sculta-reins/tree/525f4a1aba7889f5e8f33bd95b426ae607575fd1) 和 e97b68d。每一步用两组已证明的两位数写出四位十进制数字，大型输出缓冲区按每个顶点 96 字节估算预留容量。数字表示有对应证明，容量估算是性能经验值。

Windows 先比对全部 258,531,715 字节，再交替执行 13 组，标准输出重定向到 NUL。每轮先把同一组模型的进程耗时相加，再取各轮总时间的中位数。

| 用例 | 改动前 | 改动后 | 耗时变化 | 更快的组数 |
|---|---:|---:|---:|---:|
| 10 个大型模型 | 369.731 毫秒 | 340.761 毫秒 | −7.84% | 13/13 |
| 12 个钟表零件 | 90.761 毫秒 | 89.430 毫秒 | −1.47% | 11/13 |

[另建目录重新编译并复测](data/windows/paired-repeat.json)时，候选源码相同，程序哈希不同。大型模型仍从 368.732 降至 346.853 毫秒（−5.93%，13/13）。钟表零件从 86.250 升至 89.493 毫秒（+3.76%，仅 3/13 更快）。小型零件没有稳定收益。这两组实验均不能推断持久化存储性能。

## 写文件时的进程耗时

命令行测试轮换启动顺序并核对输出哈希。22 个官方用例各测 15 轮，其他用例各测 9 轮。每个用例取中位数后求和。Windows 的挤出压力用例最大为 1024，Linux 还测了 2048 和 4096。

| 用例，毫秒 | 上游 | fat LTO | Sculta Reins | 快于 LTO |
|---|---:|---:|---:|---:|
| Windows · CLI ×22 | 474.326 | 261.505 | 166.413 | 22/22 |
| WSL2 · CLI ×22 | 32.377 | 27.902 | 18.698 | 17/22 |
| Windows · 钟表 ×7 | 226.203 | 153.085 | 82.097 | 7/7 |
| WSL2 · 钟表 ×7 | 61.159 | 53.142 | 28.187 | 7/7 |
| Windows · 压力 ×5 | 270.459 | 207.579 | 113.295 | 5/5 |
| WSL2 · 压力 ×7 | 161.321 | 140.093 | 57.284 | 7/7 |

WSL2 下落后于 LTO 的用例为 `box`、`pipe`、`extrude`、`sweep` 和 `offset`，差距约 3–23 微秒。查看 [Windows 单项](data/windows/summary.csv)、[WSL2 单项](data/wsl/summary.csv)、[Windows 每轮数据](data/windows/raw.csv)和 [WSL2 每轮数据](data/wsl/raw.csv)。Windows 命令行测试中的 RSS 为 0 表示未采集。CSV 中哈希字段为前缀。

10 个大型模型测 7 轮，12 个钟表零件测 9 轮。下表改用整组总时间的中位数，单位为毫秒。首列数字链接到各轮数据。

| 文件系统 · 件数 | 上游 | fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · [10](data/windows/ultra_complex.json) | 1121.576 | 942.684 | 436.974 |
| WSL2 · [10](data/wsl/ultra_complex.json) | 771.155 | 675.019 | 406.569 |
| WSL2 tmpfs · [10](data/wsl/tmpfs/ultra_complex.json) | 663.169 | 550.717 | 287.821 |
| Windows · [12](data/windows/demo_watch.json) | 274.684 | 153.393 | 89.871 |
| WSL2 · [12](data/wsl/demo_watch.json) | 115.009 | 112.362 | 99.670 |
| WSL2 tmpfs · [12](data/wsl/tmpfs/demo_watch.json) | 26.017 | 22.539 | 12.813 |

WSL2 大文件测试的变异系数达到 86.5%–93.9%。在内存文件系统 tmpfs 上重测后均低于 2.5%。两组结果均保留，后者排除了持久化存储。

另一个库内测试做了 10 组对比。两种实现各生成 30,000 个盒子，合计输出均为 9,100,256 字节，内容一致。内存中参考实现与内核的中位耗时分别为 [Windows 47.408 → 3.477 毫秒](data/windows/box.json)和 [WSL2 46.312 → 2.447 毫秒](data/wsl/box.json)。这个测试内嵌参考实现，省去了进程启动，做的工作也有变化。不要把纯几何部分的倍率套用到整个应用。[WSL2 tmpfs 重测](data/wsl/tmpfs/box.json)

## 10.15 GiB 导出与缓冲成本

8 个大型模板各重复 3 次，每个版本生成 24 个文件。空设备取 3 轮中位数。磁盘只测 1 轮。逐文件哈希比对在计时之外进行。写入完成后，存储同步可能还需要等待。单轮结果容易受到测试顺序、缓存和虚拟磁盘影响。

| 输出位置，秒 | 上游 | fat LTO | Sculta Reins |
|---|---:|---:|---:|
| [Windows](data/windows/volume.json) · NUL | 33.828 | 30.246 | 10.853 |
| [WSL2](data/wsl/volume.json) · /dev/null | 24.484 | 19.987 | 9.462 |
| Windows · 写入 | 37.367 | 34.490 | 29.264 |
| WSL2 · 写入 | 28.985 | 23.767 | 14.516 |
| Windows · 写入并同步 | 50.958 | 48.370 | 30.114 |
| WSL2 · 写入并同步 | 32.264 | 85.329 | 73.144 |

在 WSL2 大文件测试中，单进程峰值常驻内存（RSS）的最大值 从 2,688 KiB 升至 767,616 KiB（约 750 MiB）。大量任务并行时，整文件缓冲可能不合适。WSL2 计入同步后慢于上游，做容量规划前应在目标磁盘上重复测试。

### 内存限制会改变选择

在[这次 Windows 测试](data/windows/bezel.json)中，[测速计划](data/windows/bezel.toml)要求输出的 24,031,723 字节逐字节相同，耗时至少降低 2%，峰值内存增长不超过 10%。每个程序预热两次，计时 17 轮。

| 程序 | 耗时中位数 | 峰值工作集 | 筛选结果 |
|---|---:|---:|---|
| 上游 | 89.615 ms | 5,156 KiB | 对照组 |
| 上游 fat LTO | 75.154 ms | 4,000 KiB | **进入后续验证** |
| Sculta Reins 改动前 | 38.229 ms | 49,808 KiB | 内存超限 |
| Sculta Reins 改动后 | 30.942 ms | 27,564 KiB | 内存超限 |

这个内存预算只用于本次性能筛选。应用本身的功能验收没有设置同样的上限，所以同一个程序可以通过功能验收，却在性能筛选中被淘汰。

## Reins 违规样例与内核吞吐量

Windows 和 WSL2 均通过干净对照并拦住 36 个预设违规样例。范围包括语法、清单、受保护项目和证明覆盖。这里只统计实际运行的 Reins 结果。不能据此推断任意绕过尝试的成功率，也未独立测量原生 Cargo 和 Clippy 的拦截率。

下表为 Release 吞吐量的 11 轮中位数，每格按 L3 保留检查 → L3+ 使用可信原语排列，数值越大越好。两种查找实现都使用条件移动，L3+ 还在同一线程交错执行四次独立查询。LZ 路径还可能包含算法变化，不能用这些倍率推算一次边界检查的成本。

| 负载 | Windows | WSL2 |
|---|---:|---:|
| LZ 编码 · RLE, MB/s | 1593 → 2262 | 2319 → 2891 |
| LZ 编码 · JSON, MB/s | 566 → 775 | 751 → 991 |
| LZ 编码 · 随机, MB/s | 160 → 1205 | 209 → 1813 |
| LZ 解码 · RLE, MB/s | 1868 → 2016 | 4068 → 4699 |
| LZ 解码 · JSON, MB/s | 1170 → 1406 | 2377 → 3082 |
| LZ 解码 · 随机, MB/s | 6469 → 6502 | 25867 → 24436 |
| 间接读取 4K, M/s | 1511 → 2020 | 1688 → 2087 |
| 间接读取 64K, M/s | 982 → 1081 | 1323 → 1573 |
| CSR 32K × 4K, M/s | 1612 → 1936 | 2284 → 2510 |
| CSR 32K × 64K, M/s | 1251 → 1302 | 1477 → 1645 |
| 查找 4K, Mq/s | 89.1 → 152.3 | 165.8 → 259.6 |
| 查找 64K, Mq/s | 29.0 → 51.9 | 61.2 → 89.9 |

WSL2 随机数据解码出现退步。契约测试中有无注解的计算结果完全相同，吞吐量分别相差 +0.14% 和 −0.37%，不足以宣称提速。[Windows 内核测试](data/windows/metrics-050.txt) · [WSL2 内核测试](data/wsl/metrics-050.txt) · [CLI 量化回归测试](data/windows/metrics-051.txt)

另用独立应用从 crates.io 安装已发布内核，检查了 100,006 个整数和格式错误的输入。参考实现、保留检查、已验证实现的端到端中位耗时分别为 [Windows 11.854 / 9.093 / 8.873 毫秒](data/windows/consumer.json)和 [WSL2 3.889 / 3.037 / 3.175 毫秒](data/wsl/consumer.json)。复用 8 次时，两个平台均为保留检查版略快。构造与复用值得分别测量。

## 复现步骤

把上文链接的指定提交检出到相邻目录，只运行可信代码。准备 Rust、Python 3.11 以上，Linux 还需 C 编译器来构建测量工具。从 Reins 仓库根目录开始，每次使用一个全新的结果目录。

```sh
cargo reins regression
cargo reins metrics
python -B -X utf8 docs/reproduce.py ../sculta-rattle ../sculta-reins ../results
```

[复现脚本](reproduce.py)调用 Sculta 的测试程序。追加 `--before PATH`，指向 525f4a1 的两个 Release 程序所在目录，即可执行[配对测试](paired.py)。大文件测试需要显式追加 `--volume`，请预留足够空间，三组累计写入超过 30 GiB。复现内存筛选时，复制上面的计划，按相对路径放置各程序，创建空的 `empty.txt`，用列出的参数运行首个程序并将标准输出以二进制保存为 `bezel.obj`。执行 `cargo reins bench bezel.toml --out result.json`。

独立应用的运行方式见[测试命令](../tests/README.zh-CN.md)。数据目录移除了本机路径和主机标识，正式验收仍需自行生成报告。
