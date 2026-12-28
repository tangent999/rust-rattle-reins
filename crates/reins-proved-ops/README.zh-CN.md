# reins-proved-ops

[English](README.md)

仅在获准的 L3 内核包中运行 cargo add reins-proved-ops@0.4.0。它提供受控的读写、缓冲区及算术原语，属于需要人工审计的可信实现。调用方仍须在 Verus 中证明约定前提。普通业务包应使用经过封装的安全接口。生产构建保留公开操作所需的内存和算术检查。

函数名中的 unchecked 或 zero_check 不承诺所有机器码都无检查。对具体构建核对汇编和基准，保留参考实现和适用的 Miri 检查。
