#!/system/bin/sh
# Blocking stage: prepare files only; do not delete live PID/lock state.
MODDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 0
DATA=${FEATHER_DATA:-/data/adb/feather}
mkdir -p "$DATA" 2>/dev/null || exit 0
for f in config.ini games.conf rules.conf apps.conf labels.conf; do
  [ -e "$DATA/$f" ] || cp "$MODDIR/etc/$f" "$DATA/$f" 2>/dev/null
done
# A deliberate manual stop lasts until the next boot or an explicit ctl.sh start.
rm -f "$DATA/stop" 2>/dev/null
exit 0
