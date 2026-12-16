#!/bin/sh
set -eu
cd "$(dirname "$0")"
[ "$(id -u)" != 0 ] && [ "$(uname -m)" = aarch64 ] || { echo '请在 Steam Frame 普通用户下运行。'; exit 2; }
root="$HOME/.local/share/frame-finger-release"
state="$root/state/settings-ui"
action=${1:-install}
case "$action" in
status)
  /opt/steamvr/bin/linuxarm64/vrpathreg show | grep frame_finger_correction || echo "未注册"
  if test -f "$state/curl-status.txt"; then cat "$state/curl-status.txt"; fi
  exit 0;;
off)
  test -f "$state/curl-mode.txt" || { echo "未安装连续手骨";exit 1; }
  printf '0\n' > "$state/curl-mode.txt"
  echo "已关闭连续手骨，保留原校准。";exit 0;;
rollback)
  if test -f "$root/curl-backup.json" && test ! -f "$state/curl-fresh-install"; then
    python3 curl-upgrade.py rollback
  elif test -f "$state/curl-fresh-install"; then
    echo "首次安装没有旧版。退出指尖调校后执行卸载，保留校准。"
    python3 stage-frame-release.py uninstall
    printf '0\n' > "$state/curl-mode.txt"
    rm -f "$state/curl-fresh-install" "$root/curl-backup.json"
  else echo "未找到本工具的备份，操作已取消。";exit 1;fi;;
install)
  echo '正在核对 SteamVR 版本和左右手参考姿态…'
  python3 compatibility.py
  systemctl --user is-active --quiet steamvr.service || { echo '请先启动 SteamVR。';exit 1; }
  tmp=$(mktemp -d)
  trap 'rm -f "$tmp/reference.bin"; rmdir "$tmp"' EXIT
  if test -f "$state/reference.bin" && [ "$(wc -c < "$state/reference.bin")" = 3968 ]; then
    cp "$state/reference.bin" "$tmp/reference.bin"
  else
    python3 reference.py "$tmp/reference.bin" || { echo '请唤醒两只手柄并收起仪表板后重试。';exit 1; }
  fi
  if test -f "$root/selection.json"; then
    python3 curl-upgrade.py install . "$tmp/reference.bin"
  else
    sh ./install.sh --dashboard --driver --experimental
    install -m 600 -D "$tmp/reference.bin" "$state/reference.bin"
    printf '13\n' > "$state/curl-mode.txt"
    touch "$state/curl-fresh-install"
  fi;;
*) echo 'install | off | status | rollback';exit 2;;
esac
echo '已写入。下次启动头显 SteamVR 时生效。'
if [ "${2:-later}" = restart ]; then systemctl --user restart steamvr.service; fi
