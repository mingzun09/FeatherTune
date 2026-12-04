# 构建与测试

## 环境

使用 Linux/WSL、Rust、Python 3、binutils 与 aarch64-linux-gnu-gcc。当前 ARM64 target 为 aarch64-unknown-linux-gnu，使用静态链接；这不能替代 Android 真机 syscall、SELinux 和固件接口验收，限制见[验证记录](VALIDATION_1.5.1.md)。

## 构建模块

~~~sh
rustup target add aarch64-unknown-linux-gnu
cargo build --locked
bash tools/build_arm64.sh
python3 build.py
~~~

产物在 dist 目录：模块 ZIP、对应源码 ZIP 和模块 SHA-256 校验文件。打包器检查 AArch64 ELF、静态链接、必需文件、LF、Unix 权限及源码/二进制摘要。修改 Rust 源码后必须重新构建。

## 完整验证

需要 curl、zip/unzip、qemu-aarch64-static。Node VM 测试会查找 node/node.exe，需确认报告没有跳过该项。

~~~sh
bash tools/validate_release.sh
~~~

完整假树测试使用 Linux 临时目录，以支持真实 UNIX socket；不要把测试数据改回 Windows 挂载路径。

## 分项验证

~~~sh
cargo check --locked
rustc --edition 2021 -O rust/main.rs -o /tmp/feather-test
FEATHER_TEST_BIN=/tmp/feather-test bash tests/run_tests_wsl.sh
python3 tests/test_policy_regressions.py
FEATHER_TEST_BIN=/tmp/feather-test python3 tests/test_web_bridge.py
python3 tests/test_packaging.py
node --check module/webroot/app.js
~~~

这些测试验证状态机、写入、恢复与控制协议，不证明续航或帧时间收益。当前结果见[验证记录](VALIDATION_1.5.1.md)，版本变化见[变更说明](../CHANGELOG.md)。
