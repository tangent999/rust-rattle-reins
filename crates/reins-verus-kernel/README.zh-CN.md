# reins-verus-kernel

[English](README.md)

使用 cargo add reins-verus-kernel@0.4.0。库包含 LZ 编解码、批量查找、索引求和、稀疏矩阵及有符号十进制转换。直接使用库无需在本地安装 Verus。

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
