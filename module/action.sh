#!/system/bin/sh
# Open the authenticated browser WebUI; mode changes remain explicit CLI operations.
MODDIR=${0%/*}
DATA=/data/adb/feather
BIN="$MODDIR/bin/feather"
[ -x "$BIN" ] || { echo '! Rust daemon is missing'; exit 1; }
if [ ! -s "$DATA/webui.token" ]; then
  "$BIN" start >/dev/null 2>&1 || exit 1
fi
token=$(cat "$DATA/webui.token" 2>/dev/null)
case "$token" in ''|*[!0-9a-f]*) echo '! WebUI token unavailable; restart daemon'; exit 1 ;; esac
[ "${#token}" -eq 64 ] || { echo '! Invalid WebUI token'; exit 1; }
am start -a android.intent.action.VIEW -d "http://127.0.0.1:7891/#token=$token" >/dev/null 2>&1 || {
  echo '! Browser could not be opened; use the manager WebUI'; exit 1;
}
echo 'FeatherTune WebUI opened'
