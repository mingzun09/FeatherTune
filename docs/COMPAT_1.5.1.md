# FeatherTune v1.5.1-rc1 兼容边界与脚本修复记录

核验日期：2026-12-04。本文描述官方机制与源码层面的设计边界；没有宣称已在手机、平板、各 ROOT 管理器或元模块组合上完成真机验证。

## 支持目标

- 安装器仅接受 arm64-v8a 与 SDK 35、36、37（Android 15、16、17）。这是一条项目发布边界，不代表这些版本上的所有厂商节点都已适配。
- Rust 二进制是必需组件。安装期在实际 MODPATH 下执行 version 并检查退出状态及输出；失败则通过管理器 abort 中止。不会把旧 shell 实现作为常驻守护进程降级。
- 运行脚本从自身位置取得实际模块目录；安装期使用管理器给出的 MODPATH，允许 modules_update 等暂存路径。FEATHER_MODDIR、FEATHER_WEBROOT 传给 Rust 入口。
- 首次安装只复制缺失的配置文件。升级不覆盖或迁移现有配置，尤其不会自动开启、关闭或重写用户已有的充电/温度配置。新安装的默认充电策略由当前默认配置决定。
- ROOT 识别使用安装器环境变量，优先 APATCH、KSU，再 MAGISK_VER_CODE；未知保持 unknown，不根据残留目录猜测。KernelSU 分支只标注 KernelSU-compatible，不将分支品牌推断为官方 KernelSU。

## 无需挂载的模块与元模块不是同一类东西

FeatherTune 当前没有 system 覆盖目录，没有 metamodule=1/true 标识，也不提供 metamount.sh、metainstall.sh 或 metauninstall.sh。它是无需分区文件挂载的普通脚本入口 + Rust daemon + WebUI 模块。运行脚本、读取配置、写可访问的 procfs/sysfs 节点不等于把模块 system 目录挂载到系统分区。

KernelSU 官方模块指南明确：只有通过 system 目录修改 /system 文件才需要提供挂载能力的元模块；脚本、sepolicy 和 system.prop 无需元模块。当前 APatch 元模块文档同样将需求限定于修改 /system 或其他分区文件的 APM。FeatherTune 可与元模块共存，但不依赖其提供 system 挂载，也不能把“没有元模块”作为拒绝安装条件。

元模块本身是模块基础设施：module.prop 中的 metamodule=1 或 metamodule=true 才是身份标识；KernelSU 提供稳定的 /data/adb/metamodule 符号链接，不能靠枚举 meta-overlayfs、httoolsST 等个别名称完整判断。特殊钩子分别控制挂载、普通模块的安装与卸载清理；同一时刻只应有一个活动元模块。元模块专属的挂载源名等要求不适用于 FeatherTune，因为它不实施此类挂载。

官方资料：

- KernelSU 模块指南：https://kernelsu.org/guide/module.html
- KernelSU 元模块指南：https://kernelsu.org/guide/metamodule.html
- APatch 元模块机制：https://apatch.dev/meta-module
- APatch 模块指南：https://apatch.dev/apm-guide.html

注意 APatch 模块指南中部分 OverlayFS 叙述仍保留旧实现背景；关于当前挂载能力如何外置，应结合独立元模块页面理解，不将旧版内置 OverlayFS 说法推广到所有版本。

## 管理器脚本与 WebUI 边界

| 环境 | 启动与管理入口 | WebUI 边界 |
| --- | --- | --- |
| KernelSU | post-fs-data.sh、service.sh、boot-completed.sh 等官方阶段；模块启用状态由管理器与脚本标记共同处理 | 官方支持 webroot/index.html，并由管理器 WebView 提供系统 API。保留安装器为 webroot 设置的权限及 SELinux 上下文。 |
| Magisk | 官方标准依赖 post-fs-data.sh 和 service.sh；本模块核心启动不依赖 boot-completed.sh | 本项目通过 action.sh 打开浏览器界面。不要把 KernelSU 的 ksu JS 桥当作普通浏览器或所有 Magisk 宿主的内建能力；第三方 WebUI 宿主需要单独验证。 |
| APatch | 官方提供 post-fs-data、post-mount、service、boot-completed 阶段；脚本使用 APATCH 环境变量区分 | 官方管理器源码加载模块 webroot，并注入名为 ksu 的 WebView 接口；API 的具体版本仍需对应管理器验证。 |
| SukiSU 等 KernelSU 分支 | 只按兼容入口设计；未逐版本独立核验 | 不因目录相同或兼容变量相同就承诺全部 API、生命周期行为均一致。 |

官方资料：

- KernelSU WebUI 文档：https://kernelsu.org/guide/module-webui.html
- Magisk 开发与启动脚本指南：https://topjohnwu.github.io/Magisk/guides.html
- APatch 启动脚本文档：https://apatch.dev/apm-guide.html
- APatch 官方 WebUI 宿主实现：https://github.com/bmax121/APatch/blob/main/app/src/main/java/me/bmax/apatch/ui/WebUIActivity.kt
- APatch 官方 JS 桥实现：https://github.com/bmax121/APatch/blob/main/app/src/main/java/me/bmax/apatch/ui/webui/WebViewInterface.kt

## 本轮局部修复

| 原缺陷 | 最小必要处理 |
| --- | --- |
| customize.sh 是被 source 的文件，末尾 exit 0 提前结束整个安装器，跳过收尾及上层钩子返回 | 删除末尾 exit，正常返回父安装器；错误使用 abort。 |
| 重复解压、递归重设 webroot 上下文可能覆盖管理器或元模块安装器已处理的状态 | 使用管理器解压结果，仅补必需可执行文件权限，保留 WebUI 上下文。 |
| 不支持的 ABI 或无法运行的二进制仍显示安装成功，并承诺 shell 降级 | 明确 SDK/ABI 发布边界；Rust version 自检失败中止。 |
| 用目录猜 ROOT 环境，按个别元模块名枚举，混淆共存与必需依赖 | 使用官方环境变量诊断，删除不完整的元模块名称判断，不要求挂载。 |
| 看护 PID 写成即将退出的 service.sh 的 PID，启动后锁状态失真 | 实际监督进程自己记录 PID；flock 持有稳定锁文件，子 daemon 不继承监督锁。 |
| 看护无停止条件，停止/升级/卸载只杀 daemon 后又被重启 | stop 标记先落盘；统一 start/stop/restart；监督在启动和子进程退出时检查 disable/remove，运行期间由 Rust 自身 tick 检查；正常监督阻塞在 wait，不另加轮询唤醒。停止时先通知监督，再向已验证身份的 daemon 发 SIGTERM，等待超时才强制终止。 |
| boot-completed 另起独立 daemon、删除锁，可能绕过监督或产生竞争 | 只调用 service.sh ensure，复用同一锁和监督逻辑；不覆盖手动 stop。 |
| post-fs-data 无条件删除 PID/锁，假设该阶段永远不可能有活实例 | 仅初始化缺失文件和重置跨启动的 stop 标记，不删除活进程身份或监督锁。 |
| 卸载直接把 cpuinfo_max/min 写入 scaling 节点，无论是否真的由本模块改动 | 删除无条件频率写入；由活 Rust daemon 自身按运行期间快照处理恢复，脚本不创建新 Rust 进程执行 restore。 |
| CLI/旧兼容入口可绕过监督并偷偷回落常驻 shell | 包装器按实际目录定位；start/stop/restart 统一服务入口，其余命令只调用 Rust。 |

停止失败或强制 SIGKILL 后不能保证硬件参数完整恢复，日志会记录；脚本不以强行写硬件最高频率来伪造“恢复成功”。Rust 原生命令和策略恢复的完整安全性还需结合其独立源码审查，不应把脚本层改进当成整机恢复保证。

## 验证与待测

- 已用 Git for Windows 的 sh -n 检查本轮 7 个安装、生命周期及包装脚本，全部通过；git diff --check 通过。
- 已在 WSL 隔离临时目录使用模拟 Rust 进程验证：并发 ensure 单实例、stop 后 ensure 不复活、由模拟 Rust 自身检查 disable/remove 后退出、异常退出后重启、SIGTERM 调用活进程清理，五项均通过。正常监督阻塞在 wait。此模拟没有访问手机节点，不能替代 Android 管理器与真机测试。
- 发布前仍需实际验证 KernelSU、Magisk、APatch 的安装/升级/禁用/卸载，带与不带元模块的共存，以及浏览器 token 入口和管理器 WebUI。
- 仍需逐机型核对节点权限、SELinux、厂商热控/充电/频率策略，观察失败日志与回退行为。没有访问权限时应诊断而非扩大权限或默认覆盖系统保护。
