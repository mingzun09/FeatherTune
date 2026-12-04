#!/system/bin/sh
MODDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 1
DATA=${FEATHER_DATA:-/data/adb/feather}
# Stop supervision first. Only the running Rust process restores its own snapshots.
# Do not write cpuinfo_max_freq/min_freq into live frequency controls here.
sh "$MODDIR/service.sh" stop || exit 1
rm -f "$DATA/state" "$DATA"/*.tmp "$DATA"/.seen.* "$DATA/.rules.clean" 2>/dev/null
# Preserve user configuration and the stop marker through uninstall cleanup.
exit 0
