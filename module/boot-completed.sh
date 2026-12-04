#!/system/bin/sh
# KernelSU/APatch safety check; Magisk starts through service.sh itself.
MODDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 0
sh "$MODDIR/service.sh" ensure
