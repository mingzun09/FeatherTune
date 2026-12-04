#!/system/bin/sh
# Sourced by the manager installer: finish by returning, never exit the caller.
SKIPUNZIP=0
DATA=/data/adb/feather

command -v ui_print >/dev/null 2>&1 || ui_print() { echo "$1"; }
if ! command -v abort >/dev/null 2>&1; then
  ui_print "! 缺少管理器 abort 函数，请从受支持的 ROOT 管理器安装"
  return 1
fi
[ -n "${MODPATH:-}" ] || abort "MODPATH 为空，安装环境异常"
ui_print "- 羽量调校 FeatherTune v1.5.1-rc1"
ABI=$(getprop ro.product.cpu.abi 2>/dev/null)
SDK=$(getprop ro.build.version.sdk 2>/dev/null)
[ "$ABI" = "arm64-v8a" ] || abort "仅支持 arm64-v8a；当前 ABI: ${ABI:-unknown}"
case "$SDK" in
  35|36|37) ;;
  *) abort "仅支持 Android SDK 35–37；当前 SDK: ${SDK:-unknown}" ;;
esac

# Detect the running installer, not stale directories left by another root solution.
ROOT_ENV=unknown
if [ "${APATCH:-}" = "true" ]; then
  ROOT_ENV="APatch ${APATCH_VER:-unknown}"
elif [ "${KSU:-}" = "true" ]; then
  ROOT_ENV="KernelSU-compatible ${KSU_VER:-unknown}"
elif [ -n "${MAGISK_VER_CODE:-}" ]; then
  ROOT_ENV="Magisk ${MAGISK_VER:-unknown}"
fi
ui_print "- 安装环境: $ROOT_ENV / ABI=$ABI / SDK=$SDK"
ui_print "- 无需 system 挂载；可与元模块共存，本模块不是元模块"

# Preserve manager-assigned WebUI contexts and permissions. Only scripts/binary need +x.
[ -f "$MODPATH/bin/feather" ] || abort "安装包缺少 Rust 守护进程 bin/feather"
chmod 0755 "$MODPATH/bin/feather" "$MODPATH"/*.sh "$MODPATH/bin/ctl.sh" "$MODPATH/bin/featherd-daemon.sh" 2>/dev/null || abort "无法设置可执行权限"
V=$(FEATHER_DATA="$MODPATH/.version-check-$$" FEATHER_MODDIR="$MODPATH" FEATHER_WEBROOT="$MODPATH/webroot" "$MODPATH/bin/feather" version 2>/dev/null)
RC=$?
[ "$RC" = "0" ] && [ -n "$V" ] || abort "Rust 二进制自检失败，不安装 shell 守护进程降级"
ui_print "- Rust 二进制可执行: $V"

# Validate before stopping the currently installed version.
mkdir -p "$DATA" 2>/dev/null || abort "无法创建用户数据目录"
sh "$MODPATH/service.sh" stop || abort "旧进程未停止，保留现有配置并中止升级"
for f in config.ini games.conf rules.conf apps.conf labels.conf; do
  if [ ! -e "$DATA/$f" ]; then
    [ -f "$MODPATH/etc/$f" ] || abort "安装包缺少默认配置: $f"
    cp "$MODPATH/etc/$f" "$DATA/$f" || abort "无法初始化配置: $f"
    ui_print "- 初始化配置: $f"
  fi
done
[ -e "$DATA/feather.log" ] || touch "$DATA/feather.log" 2>/dev/null
ui_print "- 升级保留全部用户配置；旧的充电/温度设置不会自动改写"
ui_print "- 安装完成，重启后生效；也可运行 bin/ctl.sh start"
ui_print "- KernelSU/APatch: WebUI；Magisk: 操作按钮打开浏览器界面"
# No exit: the parent installer and any metainstall hook must finish cleanup.
