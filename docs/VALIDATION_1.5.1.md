# v1.5.1-rc1 验证记录

日期：2026-12-04。主机：Windows + WSL Ubuntu 24.04，rustc 1.99.1，AArch64 GNU交叉链接器、qemu-aarch64-static。

## 最终结果

| 检查 | 结果 | 范围 |
|---|---|---|
| cargo check --locked | 通过 | 当前Rust源码 |
| 原生release构建 | 通过 | x86_64 Linux测试程序 |
| ARM64 release静态构建 | 通过 | 实际放入模块的ELF64 AArch64；无PT_INTERP |
| ARM64 version冒烟 | 通过 | qemu执行真实模块二进制，输出v1.5.1-rc1 (10101) |
| ARM64端到端假节点回归 | 119/119 | 拓扑、场景、频率、cgroup、实验线程、HTTP、真实UNIX socket、停止还原等 |
| 策略专项回归 | 5/5 | 单调时钟、请求不推进tick、boost到期、日常→游戏/性能档释放、保留外部低上限、PID/停止/恢复、disable |
| WebUI与控制桥 | 10/10 | 9组真实daemon/假节点网络测试 + 1组Node VM；含字符串回调、token、错误不假成功 |
| 发布包保护 | 7/7 | ELF架构/解释器/损坏header、文本LF/BOM、源码摘要 |
| 修改后Shell与JS语法 | 通过 | sh -n、node --check |
| git diff --check | 通过 | 最终文本差异 |

合计141项自动测试通过。另有兼容审查agent完成7个脚本语法和5类隔离监督模拟；该模拟不是手机管理器验收。

最终ARM64 daemon：1,651,568字节。

- target: aarch64-unknown-linux-gnu，static
- source_sha256: 621c06bfcd5beb4a1dba5c5ad8aab8f25914498589cc07d2f8264c6539843cf7
- binary_sha256: c38466aed50eca58c674d725959d5d4f9c6ec807a47654aceb8f3322cbb6fc76

打包器会再次验证源码摘要与二进制摘要，源码变动后必须重新构建。ZIP自身SHA-256在旁边的校验文件中，不能将binary_sha256当作ZIP校验值。

## 关键测试改进

旧全套脚本将假节点放在Windows挂载目录，该目录不支持AF_UNIX；旧版本CLI可回退本地计算，使若干“socket”用例实际上没测到daemon通道。此次将整个假树移至Linux临时目录，强制断言控制socket真实存在且权限0600。停止测试等待真实daemon退出，再检查原值还原；最终119项包含这条新增断言。

第一次ARM64全套因此发现2个恢复失败；调整测试环境并增加上述断言后，最终119项全部通过。没有用忽略失败或删除恢复断言来通过测试。

## 未验证的部分与构建限制

- adb devices无连接设备；没有在一加15上安装、修改节点或刷入内核。
- Android15/16/17、KSU/Magisk/APatch及元模块是安装/工程兼容目标，尚未逐组合真机测试；厂商权限、SELinux、cgroup布局和BPF版本必须实机核对。
- 没有本轮电流积分、日常耗电、冷启动或p95/p99帧时间数据，不能据此声称省电百分比或流畅性提升。
- 保留现有MIUIX风格布局并验证JS行为；本轮无界面浏览器截图尝试没有生成可验收截图，未完成视觉与无障碍验收。
- 当前产物采用Linux GNU静态target，不是Android NDK target。链接器报告std中getaddrinfo/getpwuid_r的静态glibc警告；监听数值loopback且无外部DNS需求，当前模拟测试通过，但不能用“没有ELF解释器”替代Android原生兼容性验收。
- Rust现有共享状态仍使用单线程static mut；本轮未做完整内存安全重构或形式验证，不能把采用Rust等同于全部unsafe代码已证明安全。
- 默认official游戏不加载新BPF程序、不强制启动SCX。light/aggressive为可选实验，不代表已经优化过厂商闭源策略。
- 新安装charge_ctrl/accel_ctrl/io_tune/gpu_tune均为0。旧配置升级保留，完整假节点回归显式开启旧功能仅为了测试既有机制，不是默认启用建议。

## 复现

在Linux/WSL的项目根目录执行：

~~~sh
bash tools/validate_release.sh
python3 build.py
~~~

需要Rust工具链、aarch64-unknown-linux-gnu target、aarch64-linux-gnu-gcc、Python3、curl、zip/unzip、qemu-aarch64-static。WebUI Node VM测试会探测node/node.exe；需确认测试报告没有skip。只运行完整假树测试时也请保留Linux临时路径，不能把data改回Windows挂载路径。
