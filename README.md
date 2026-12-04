# 羽量调校 · FeatherTune

面向一加 15 / SM8850 的场景功耗调校模块，采用 Rust 守护进程和 MIUIX 风格 WebUI。

**当前版本：v1.5.1-rc1 · 候选版**。已通过自动回归，省电幅度、帧时间与具体固件表现仍待真机验证。

## 功能

- 日常、应用启动、熄屏和游戏场景自动切换，支持按应用配置策略。
- 按实际 CPU 拓扑和频率表调校，支持可用的 cgroup uclamp 接口。
- 游戏默认交还厂商 SCX/hmbird 策略，线程规则与参数调校作为可选实验。
- WebUI 提供状态查看、模式切换、应用管理和诊断入口。

## 兼容目标

Android 15–17（SDK 35–37）、ARM64；KernelSU / Magisk / APatch。无需 system/vendor 文件覆盖，可与元模块共存。具体管理器与 ROM 的验证边界见[兼容说明](docs/COMPAT_1.5.1.md)。

## 安装与使用

1. 在 ROOT 管理器中从本地安装模块 ZIP，然后重启。
2. KSU/APatch 可从模块 WebUI 进入；Magisk 点击模块“操作”打开浏览器界面。
3. 首次保持 `auto + official`；升级会保留已有配置。

~~~sh
su -c 'sh /data/adb/modules/feather_tune/bin/ctl.sh status'
su -c 'sh /data/adb/modules/feather_tune/bin/ctl.sh doctor'
~~~

配置管理、关闭调优及采样方法见[使用说明](docs/USAGE.md)。

## 文档

- [变更说明](CHANGELOG.md)
- [构建与测试](docs/BUILD.md)
- [SM8850 / WALT / hmbird 源码研究](docs/RESEARCH_2026-12-04.md)
- [当前版本验证记录](docs/VALIDATION_1.5.1.md)

## 参考与许可

参考[一加内核](https://github.com/OnePlusOSS/android_kernel_oneplus_sm8850/tree/oneplus/sm8850_b_16.0.0_oneplus_15)、[配套厂商模块](https://github.com/OnePlusOSS/android_kernel_modules_and_devicetree_oneplus_sm8850)、[MW_CpuTurboScheduler](https://github.com/MoWei-2077/MW_CpuTurboScheduler) 和 [AsoulOpt](https://github.com/nakixii/Magisk_AsoulOpt)。本项目 WebUI 采用 MIUIX 视觉风格。

使用 [GPL-3.0](LICENSE) 许可。
