# reins-verus-kernel

[English](README.md)

使用 cargo add reins-verus-kernel@0.5.0。库包含 LZ 编解码、批量查找、索引求和、稀疏矩阵及有符号十进制转换。直接使用库无需在本地安装 Verus。

```rust
use reins_verus_kernel::{VerifiedSortedVec, encode_zero_check, decode_zero_check};

let data = vec![1, 2, 2, 5, 10];
let sorted = VerifiedSortedVec::new(data).expect("input sorted");
let result = sorted.batch_lower_bound_zero_check(&[2, 0, 8, 11, 5]);
assert_eq!(result, vec![1, 0, 4, 5, 3]);

let input = b"abcabcabcabc";
let encoded = encode_zero_check(input);
assert_eq!(decode_zero_check(&encoded, input.len()).as_deref(), Ok(input.as_slice()));
```

先构造一次已排序向量并复用。批量查找返回首个大于等于目标的索引，找不到时返回长度，四路交错在单线程上运行，短尾使用标量路径。编码器除哈希表外还用 1 KiB 前缀缓存。数据格式专属 Reins，不能用于 gzip 或 DEFLATE。

历史名称 zero_check 不保证没有任何运行时检查。库内核的结论依赖模型、规格和可信原语，调用方不会自动获得同等级证明。

## 十进制行和限长缓冲区

`append_decimal_line(&mut buf, n)` 支持全部 i64，包括最小值，追加十进制数字与一个 LF。
`append_bounded(&mut buf, bytes, limit)` 只在已有前缀和新数据总长不超限时整段写入，否则返回 false 且原缓冲区保持不变。两者均不保证系统内存分配一定成功。
参考实现可退回标准库十进制格式化，以及 checked_add 核对长度后调用 extend_from_slice。
用源码仓库中的 tests/component_consumer.py 比较参考版、手动检查版和已证明版，另测调用方集成行为。
