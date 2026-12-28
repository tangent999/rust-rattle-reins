# reins-contracts

[English](README.md)

在目标包中运行 cargo add reins-contracts@0.4.0。默认功能会引入属性宏。该库适用于 no_std，支持 requires 前提、ensures 后置条件、modifies 修改范围、循环不变量、编译期断言以及 NonEmptySlice 和 BoundedUsize 等类型。

调试断言用于发现常见调用错误。正式的有界结论必须来自匹配的 Kani 验证入口，输入域及展开界限应单独记录。发布程序不能依靠已擦除的调试断言保证安全。CLI 需另行安装。
