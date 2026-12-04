# 使用说明

## 安装与界面

在 ROOT 管理器中从本地安装模块 ZIP 并重启。安装目标为 Android 15–17、ARM64，具体限制见[兼容说明](COMPAT_1.5.1.md)。

KSU/APatch 等支持模块 WebUI 的管理器可打开模块界面；实际桥接能力取决于版本与授权。Magisk 原生没有内置模块 WebUI，可点击模块“操作”按钮打开浏览器界面。

浏览器直接访问本机 7891 端口时可查看公开状态，修改和诊断自检需要 token 或 ROOT 管理器桥。操作按钮会携带 token，页面读取后清除 URL 片段并放入当前会话缓存；不要分享含 token 的链接。

首次建议保留 auto 场景与 official 游戏档。light 的帧率设置、aggressive 的频率地板和线程规则均为实验选项，需逐游戏对照。

## 配置与命令

用户配置位于 /data/adb/feather。升级保留 config.ini、apps.conf、games.conf、rules.conf 和 labels.conf；因此旧配置中已经开启的附加调优不会被升级自动关闭。

~~~sh
ctl=/data/adb/modules/feather_tune/bin/ctl.sh
su -c "sh $ctl status"
su -c "sh $ctl doctor"
su -c "sh $ctl mode auto"
su -c "sh $ctl set intensity 50"
su -c "sh $ctl set enable 0"
~~~

关闭调优时由存活 daemon 使用其快照还原。没有有效快照时不会用硬件最高频率冒充原始值；禁用模块并重启可重新应用厂商启动配置。

新安装默认关闭旧版充电控制、温度改写和 I/O/GPU 附加调优。当前策略说明与变更见[变更说明](../CHANGELOG.md)。

## 真机对照采样

采样脚本仅在手动执行时运行；以下命令耗时约 10 分钟，输出文件必须不存在：

~~~sh
su -c 'sh /data/adb/modules/feather_tune/bin/sample.sh 600 /data/local/tmp/feather-A.csv'
~~~

CSV 电池字段保留原始值，不猜测 mA/µA 或单芯/整包电压。固定亮度、网络、刷新率、SOC 和环境温度做 ABBA 对照，同时比较积分能量、p95/p99 帧时间、启动延迟、通知与音频表现。详细方法见[源码研究与验收方法](RESEARCH_2026-12-04.md)。
