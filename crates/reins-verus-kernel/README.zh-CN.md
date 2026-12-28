# reins-verus-kernel

[English](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/README.md) · [Rust API](https://docs.rs/reins-verus-kernel/) · [验证指南](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/local.zh-CN.md)

这个库提供批量查找、按索引求和、稀疏矩阵乘法、LZ 编解码和十进制输出等函数。可以像使用普通 Rust 库一样调用这些安全接口，本机无需安装 Verus 或 Reins CLI。

```sh
cargo add reins-verus-kernel
```

## 追加十进制记录，保留原有前缀

```rust
use reins_verus_kernel::{append_bounded, append_decimal_line};

let mut line = b"id=".to_vec();
append_decimal_line(&mut line, -42);
assert_eq!(line, b"id=-42\n");

assert!(!append_bounded(&mut line, b"more", 8));
assert_eq!(line, b"id=-42\n");
```

`append_decimal_line` 支持所有 `i64` 值，包括最小值。每次写入一个整数和一个 LF 换行符。只需要数字时用 `append_decimal`。`append_bounded` 的长度上限包括已有内容。示例中的缓冲区已有 7 字节，再写 4 字节会超过 8 字节的限制，因此函数返回 `false`，缓冲区保持原样。长度符合要求时，系统仍可能分配内存失败。

## 在有序数组中批量查找

```rust
use reins_verus_kernel::VerifiedSortedVec;

let positions = VerifiedSortedVec::new(vec![1, 2, 2, 5, 10])
    .map(|sorted| sorted.batch_lower_bound_zero_check(&[2, 0, 8, 11, 5]));
assert_eq!(positions, Some(vec![1, 0, 4, 5, 3]));
```

输入无序时，构造函数返回 `None`。数据有序时，只需构造一次，就能反复用来查询。每个查询返回第一个大于等于目标值的元素下标。没有符合条件的元素时，返回数组长度。示例中有两个 `2`，查询结果取第一个的下标 `1`。

实现会在一个线程里交错执行四次独立查找，剩余查询单独处理。[数值内核源码](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/perf_kernels.rs)还提供了按索引求和的 `VerifiedIndexMap` 和计算稀疏矩阵与向量乘积的 `VerifiedCsrMatrix`。

## 编码后再还原字节串

```rust
use reins_verus_kernel::{decode_zero_check, encode_zero_check};

let input = b"abcabcabcabc";
let encoded = encode_zero_check(input);
let result = decode_zero_check(&encoded, input.len());
assert_eq!(result.as_deref(), Ok(input.as_slice()));
```

解码器的第二个参数限制输出长度。编码器除了哈希表还使用 1 KiB 的前缀缓存。这里使用 Reins 自定义的编码格式，与 DEFLATE 和 gzip 不兼容。

## 证明覆盖哪些内容？

Verus 按照[编解码规格](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_codec.rs)、[十进制规格](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_decimal.rs)和[数值计算规格](https://github.com/tangent999/rust-rattle-reins/blob/main/crates/reins-verus-kernel/src/spec_kernels.rs)验证库内实现。证明依赖相应模型和 `reins-proved-ops` 中的可信实现。接入自己的项目后，调用方仍需做集成测试。

名字带 `zero_check` 的函数仍可能保留运行时检查。建议用自己的数据比较保留常规检查的实现和优化实现，把初始化与复用的耗时分开测。可参考[独立应用示例](https://github.com/tangent999/rust-rattle-reins/blob/main/tests/component_consumer.py)和[实测报告](https://github.com/tangent999/rust-rattle-reins/blob/main/docs/benchmarks.zh-CN.md)。
