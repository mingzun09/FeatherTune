#!/system/bin/sh
# One entry point for boot, CLI and WebUI. The Rust daemon owns hardware restore.
MODDIR=$(CDPATH= cd "${0%/*}" 2>/dev/null && pwd -P) || exit 1
DATA=${FEATHER_DATA:-/data/adb/feather}
BIN="$MODDIR/bin"
STOP="$DATA/stop"
SUPPID="$DATA/supervisor.pid"
export FEATHER_DATA="$DATA" FEATHER_MODDIR="$MODDIR" FEATHER_WEBROOT="$MODDIR/webroot"
mkdir -p "$DATA" 2>/dev/null || exit 1

log() { echo "[$(date '+%m-%d %H:%M:%S')] supervisor: $*" >> "$DATA/feather.log"; }
read_pid() {
  p=$(cat "$1" 2>/dev/null)
  case "$p" in ''|*[!0-9]*|0|1) return 1 ;; esac
  printf '%s' "$p"
}
pid_is() {
  case "$1" in ''|*[!0-9]*|0|1) return 1 ;; esac
  kill -0 "$1" 2>/dev/null || return 1
  cmd=$(tr '\000' ' ' 2>/dev/null < "/proc/$1/cmdline")
  case "$2:$cmd" in
    supervisor:*"$MODDIR/service.sh --supervise"*|supervisor:*"/feather_tune/service.sh --supervise"*|supervisor:*"$DATA/supervisor.sh"*) return 0 ;;
    daemon:*"$BIN/feather run"*|daemon:*"/feather_tune/bin/feather run"*|daemon:*"/feather_tune/bin/shell/featherd-daemon.sh run"*) return 0 ;;
  esac
  return 1
}
should_stop() {
  [ -e "$STOP" ] || [ -e "$MODDIR/disable" ] || [ -e "$MODDIR/remove" ] || [ ! -x "$BIN/feather" ]
}
wait_dead() {
  n=0
  while pid_is "$1" "$2"; do
    [ "$n" -ge 10 ] && return 1
    sleep 1
    n=$((n + 1))
  done
  return 0
}
stop_all() {
  : > "$STOP" || return 1
  # Older releases saved service.sh's PID instead of the actual supervisor PID.
  # Discover only that legacy supervisor by its exact private script path.
  for procfile in /proc/[0-9]*/cmdline; do
    old=${procfile%/cmdline}; old=${old##*/}
    oldcmd=$(tr '\000' ' ' 2>/dev/null < "$procfile")
    case "$oldcmd" in *"$DATA/supervisor.sh"*) kill "$old" 2>/dev/null ;; esac
  done
  sup=$(read_pid "$SUPPID")
  pid_is "$sup" supervisor && kill "$sup" 2>/dev/null
  daemon=$(read_pid "$DATA/featherd-daemon.pid")
  pid_is "$daemon" daemon && kill "$daemon" 2>/dev/null
  if ! wait_dead "$daemon" daemon; then
    log "daemon did not exit after SIGTERM; forcing stop (restore may be incomplete)"
    pid_is "$daemon" daemon && kill -9 "$daemon" 2>/dev/null
  fi
  if ! wait_dead "$sup" supervisor; then
    pid_is "$sup" supervisor && kill -9 "$sup" 2>/dev/null
  fi
  if pid_is "$daemon" daemon || pid_is "$sup" supervisor; then
    log "stop failed: process still alive"
    return 1
  fi
  rm -f "$SUPPID" "$DATA/featherd-daemon.pid" "$DATA/control.sock"
  rm -rf "$DATA/.sup.lock"
  return 0
}
supervise() {
  command -v flock >/dev/null 2>&1 || { log "flock unavailable; refusing unsafe duplicate supervision"; return 1; }
  # Keep the lock inode stable. Child daemon closes fd 9 so it cannot retain this lock.
  exec 9>"$DATA/.supervisor.lock" || return 1
  flock -n 9 || return 0
  should_stop && return 0
  echo $$ > "$SUPPID" || return 1
  child=
  cleanup() {
    trap '' TERM INT HUP
    if pid_is "$child" daemon; then
      kill "$child" 2>/dev/null
      wait_dead "$child" daemon || { pid_is "$child" daemon && kill -9 "$child" 2>/dev/null; }
    fi
    [ -n "$child" ] && wait "$child" 2>/dev/null
    [ "$(cat "$SUPPID" 2>/dev/null)" = "$$" ] && rm -f "$SUPPID"
  }
  trap 'exit 0' TERM INT HUP
  trap cleanup EXIT
  # Preserve the bounded boot-time readiness check without a permanent polling loop.
  tries=0
  while [ "$tries" -lt 30 ]; do
    should_stop && return 0
    ready=0
    for policy in "${FEATHER_SYS_ROOT:-/sys}/devices/system/cpu/cpufreq"/policy*; do
      [ -d "$policy" ] && { ready=1; break; }
    done
    [ "$ready" = 1 ] && break
    sleep 1 9>&-
    tries=$((tries + 1))
  done
  delay=2
  while ! should_stop; do
    "$BIN/feather" run 9>&- >/dev/null 2>&1 &
    child=$!
    # Normal operation blocks in wait: Rust checks lifecycle flags in its own tick.
    wait "$child"
    rc=$?
    child=
    should_stop && break
    if [ "$rc" = "3" ]; then
      log "another Rust daemon owns the lock; leaving it running without a second supervisor"
      break
    fi
    log "daemon exited rc=$rc; retry in ${delay}s"
    remaining=$delay
    while [ "$remaining" -gt 0 ] && ! should_stop; do
      sleep 1 9>&-
      remaining=$((remaining - 1))
    done
    [ "$delay" -lt 30 ] && delay=$((delay * 2))
    [ "$delay" -gt 30 ] && delay=30
  done
}
start_supervisor() {
  should_stop && return 0
  # Preserve the manager's BusyBox ash when detaching; POSIX sh also works for CLI.
  shell=$(readlink "/proc/$$/exe" 2>/dev/null)
  case "$shell" in
    */busybox) set -- "$shell" sh "$MODDIR/service.sh" --supervise ;;
    *) set -- sh "$MODDIR/service.sh" --supervise ;;
  esac
  if command -v setsid >/dev/null 2>&1; then
    setsid "$@" 8>&- </dev/null >/dev/null 2>&1 &
  else
    "$@" 8>&- </dev/null >/dev/null 2>&1 &
  fi
}
# Serialize explicit lifecycle requests; detached supervision closes control fd 8.
case "${1:-boot}" in
  start|stop|restart)
    command -v flock >/dev/null 2>&1 || { log "flock unavailable"; exit 1; }
    exec 8>"$DATA/.control.lock" || exit 1
    flock -x 8 || exit 1
    ;;
esac
case "${1:-boot}" in
  stop) stop_all ;;
  restart) stop_all && rm -f "$STOP" && start_supervisor ;;
  start) rm -f "$STOP" && start_supervisor ;;
  ensure|boot) start_supervisor ;;
  --supervise) supervise ;;
  *) echo "usage: service.sh [start|stop|restart|ensure]" >&2; exit 2 ;;
esac
