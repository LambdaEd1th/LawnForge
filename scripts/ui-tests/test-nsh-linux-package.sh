#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

if [[ $# != 1 || -z ${DISPLAY:-} ]]; then
  echo "usage: xvfb-run -a dbus-run-session -- bash $0 <installed-package.deb>" >&2
  exit 2
fi

archive="$1"
app_name="Ed1th's PvZ Toolkit"
app_id=io.github.lambdaed1th.pvz-toolkit
launcher=/usr/bin/pvz-toolkit
binary=/opt/pvz-toolkit/Ed1thsPvZToolkit
version="$(dpkg-deb -f "$archive" Version)"
arch="$(dpkg-deb -f "$archive" Architecture)"
[[ "$arch" == amd64 || "$arch" == arm64 ]]
[[ "$(dpkg --print-architecture)" == "$arch" ]]
[[ "$(dpkg-deb -f "$archive" Package)" == pvz-toolkit ]]
[[ "$(dpkg-query -W -f='${Status} ${Architecture} ${Version}' pvz-toolkit)" == "install ok installed $arch $version" ]]
[[ "$(readlink "$launcher")" == "$binary" ]]
grep -Fxq "Exec=$launcher" "/usr/share/applications/$app_id.desktop"
grep -Fq "\"id\":\"$app_id\"" /opt/pvz-toolkit/nsh/app.json
links="$(ldd "$binary")"
if ! grep -Fq 'libgtk-4.so' <<< "$links" || grep -Ei 'not found|webkit|javascriptcore' <<< "$links"; then
  echo "Unexpected runtime libraries for $binary:" >&2
  printf '%s\n' "$links" >&2
  exit 1
fi

runtime="$(mktemp -d "${TMPDIR:-/tmp}/pvz-nsh-gtk-smoke.XXXXXX")"
export PVZ_TOOLKIT_CONFIG_DIR="$runtime/toolkit"
export XDG_CONFIG_HOME="$runtime/config" XDG_CACHE_HOME="$runtime/cache" XDG_DATA_HOME="$runtime/data"
export GDK_BACKEND=x11 GSK_RENDERER=cairo
# Start outside the installed directory so resource lookup cannot accidentally
# depend on the current directory or on the source checkout.
cd "$runtime"
env -u NSH_APP_DIR -u NSH_CHUNK_DIR "$launcher" > startup.log 2>&1 &
app_pid=$!
stop_app() {
  kill "$app_pid" 2>/dev/null || true
  for _ in {1..20}; do
    kill -0 "$app_pid" 2>/dev/null || break
    sleep 0.1
  done
  kill -KILL "$app_pid" 2>/dev/null || true
  wait "$app_pid" 2>/dev/null || true
}
trap stop_app EXIT

ready=0
for _ in {1..120}; do
  kill -0 "$app_pid" 2>/dev/null || break
  if xwininfo -name "$app_name" > window.log 2>/dev/null && grep -q 'Map State: IsViewable' window.log; then
    window_id="$(awk '/Window id:/ {print $4; exit}' window.log)"
    props="$(xprop -id "$window_id" WM_CLASS _NET_WM_PID 2>/dev/null || true)"
    if grep -Fxq "_NET_WM_PID(CARDINAL) = $app_pid" <<< "$props" && grep -Fq "$app_id" <<< "$props"; then
      ready=$((ready + 1))
      if [[ $ready == 3 ]]; then
        printf 'The installed %s %s package opened a viewable GTK window.\n' "$arch" "$version"
        exit 0
      fi
    else
      ready=0
    fi
  else
    ready=0
  fi
  sleep 0.25
done

echo "The installed $arch package did not open a viewable GTK window (logs: $runtime)." >&2
sed -n '1,120p' startup.log window.log >&2
exit 1
