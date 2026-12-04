#!/system/bin/sh
# Compatibility name only; lifecycle always goes through the unified Rust controller.
BINDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 1
[ "$#" -gt 0 ] || set -- status
exec sh "$BINDIR/ctl.sh" "$@"
