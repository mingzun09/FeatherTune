#!/system/bin/sh
# Stable CLI/WebUI wrapper. Rust is mandatory; no shell daemon fallback.
BINDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 1
MODDIR=${BINDIR%/*}
export FEATHER_MODDIR="$MODDIR" FEATHER_WEBROOT="$MODDIR/webroot"
case "${1:-}" in
  start|stop|restart) exec sh "$MODDIR/service.sh" "$1" ;;
esac
[ -x "$BINDIR/feather" ] || { echo "err=no_rust_binary" >&2; exit 1; }
exec "$BINDIR/feather" "$@"
