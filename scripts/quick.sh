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
uninstall)
  systemctl --user is-active --quiet steamvr.service || { echo '请先启动 SteamVR。'; exit 1; }
  python3 -B manage-head.py local-remove;;
rollback)
  if test -f "$root/curl-backup.json" && test ! -f "$state/curl-fresh-install"; then
    python3 curl-upgrade.py rollback
  elif test -f "$state/curl-fresh-install"; then
    echo "首次安装没有旧版。退出指尖调校后执行卸载，保留校准。"
    python3 -B manage-head.py local-remove
  else echo "未找到本工具的备份，操作已取消。";exit 1;fi;;
install)
  echo '正在准备左右手参考姿态并清理旧驱动…'
  systemctl --user is-active --quiet steamvr.service || { echo '请先启动 SteamVR。';exit 1; }
  if [ "${2:-later}" = restart ]; then python3 -B manage-head.py local-restart || { code=$?; [ "$code" = 10 ] && exit 0; exit "$code"; }; exit 0; fi
  python3 -B manage-head.py local-install || { code=$?; [ "$code" = 10 ] && exit 0; exit "$code"; };;
*) echo 'install | off | status | rollback | uninstall';exit 2;;
esac
if [ "$action" = uninstall ]; then
  echo '已卸载头显驱动，保留本项目校准。下次启动头显 SteamVR 时生效。'
else
  echo '已写入。下次启动头显 SteamVR 时生效。'
fi
if [ "${2:-later}" = restart ]; then systemctl --user restart steamvr.service; fi
