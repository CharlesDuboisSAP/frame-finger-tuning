#!/bin/sh
# Historical upstream bootstrap only. For this fork use the Windows release or scripts/build-headset.sh.
set -eu
auto=0
if [ "$#" -eq 0 ]; then
    auto=1
    set -- https://github.com/SgZincanya/frame-finger-tuning/releases/download/tuning-v1.0.0/frame-finger-tuning-arm64.tar.gz \
        d5a68e391766622ddaecd19a8d350fc8c9d8a84f8b3e313f948cd47ed63d0320 \
        --dashboard --driver --experimental
fi
if [ "$#" -lt 2 ] || [ "$#" -gt 5 ]; then
    echo "Usage: sh install-frame-release.sh <release-archive-https-url> <sha256> [--dashboard] [--driver] [--experimental]" >&2
    exit 2
fi
for option in "${3:-}" "${4:-}" "${5:-}"; do
    case "$option" in ""|--dashboard|--driver|--experimental) ;; *) echo "Unknown option: $option" >&2; exit 2;; esac
done
case "$1" in https://*) ;; *) echo "HTTPS required" >&2; exit 2;; esac
case "$(uname -s):$(uname -m)" in Linux:aarch64) ;; *) echo "Steam Frame ARM64 required" >&2; exit 2;; esac
[ "$(id -u)" -ne 0 ] || { echo "Run as the Frame user, without sudo" >&2; exit 2; }
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
    --connect-timeout 10 --max-time 180 --max-filesize 67108864 -o "$tmp/release.tar.gz" -- "$1"
python3 - "$tmp" "$2" "$auto" <<'PY'
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path, PurePosixPath

directory, expected = Path(sys.argv[1]), sys.argv[2]
archive = directory / "release.tar.gz"
with archive.open("rb") as stream:
    actual = hashlib.file_digest(stream, "sha256").hexdigest()
if not re.fullmatch(r"[0-9a-f]{64}", expected) or actual != expected:
    sys.exit("Release SHA-256 mismatch")
output = directory / "payload"
output.mkdir()
with tarfile.open(archive, "r:gz") as tar:
    seen = set()
    size = 0
    for item in tar:
        path = PurePosixPath(item.name)
        if (not path.parts or path.is_absolute() or ".." in path.parts
                or path in seen or not (item.isfile() or item.isdir()) or item.issparse()):
            sys.exit("Unsafe release archive")
        seen.add(path)
        size += item.size
        if len(seen) > 256 or size > 128 * 1024 * 1024:
            sys.exit("Release archive exceeds limits")
        target = output.joinpath(*path.parts)
        if item.isdir():
            target.mkdir(parents=True, exist_ok=True)
        else:
            target.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(item) as source, target.open("xb") as destination:
                shutil.copyfileobj(source, destination)
if not (output / "install.sh").is_file():
    sys.exit("Release installer missing")

if sys.argv[3] == "0":
    sys.exit(0)

root = Path.home() / ".local/share/frame-finger-release"
if root.resolve() != root:
    sys.exit("插件目录包含符号链接，安装已停止。")
root.mkdir(parents=True, exist_ok=True)
driver = root / "frame_finger_correction"
selection = root / "selection.json"
manifest = root / "dashboard.vrmanifest"
flags = ("--dashboard", "--driver", "--experimental")


def verified_payload(folder):
    manifest_path = folder / "payload.json"
    if manifest_path.is_symlink() or not manifest_path.is_file():
        sys.exit("缺少可验证的安装清单。")
    records = json.loads(manifest_path.read_text())
    for name, checksum in records.items():
        source = folder / name
        if (not name or Path(name).name != name or name in (".", "..") or source.is_symlink()
                or not source.is_file() or hashlib.sha256(source.read_bytes()).hexdigest() != checksum):
            sys.exit("安装文件校验失败。")
    generation = hashlib.sha256(json.dumps(records, sort_keys=True).encode()).hexdigest()
    return records, generation


def close_panel(executable):
    for entry in Path("/proc").iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            if entry.stat().st_uid != os.getuid() or (entry / "exe").readlink() != executable:
                continue
            fd = os.pidfd_open(int(entry.name))
            try:
                if (entry / "exe").readlink() == executable:
                    signal.pidfd_send_signal(fd, signal.SIGTERM)
            finally:
                os.close(fd)
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue


def wait_for_panel():
    state = root / "state/settings-ui"
    if state.resolve() != state:
        sys.exit("插件设置目录包含符号链接，安装已停止。")
    state.mkdir(parents=True, exist_ok=True)
    fd = os.open(state / "session.lock", os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "a") as lock:
        for _ in range(40):
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return
            except BlockingIOError:
                time.sleep(.1)
    sys.exit("旧面板尚未退出。关闭它后重新运行同一条命令即可。")


def run(*args):
    subprocess.run(args, check=True)


def install():
    run("sh", str(output / "install.sh"), *flags)


def upgrade(current):
    old = root / "releases" / current
    if old.resolve() != old:
        sys.exit("旧版安装目录包含符号链接，安装已停止。")
    records, generation = verified_payload(old)
    if generation != current or "stage-frame-release.py" not in records:
        sys.exit("无法验证旧版安装，已保留原有插件。")
    backup = Path(tempfile.mkdtemp(prefix="frame-finger-before-upgrade-", dir=root.parent))
    rollback = backup / "payload"
    rollback.mkdir()
    for name in [*records, "payload.json"]:
        shutil.copy2(old / name, rollback / name)
    for name in ("preferences.txt", "language.txt", "dynamic-baselines.txt"):
        source = root / "state/settings-ui" / name
        if source.is_file() and not source.is_symlink():
            shutil.copy2(source, backup / name)
    print(f"旧版和设置已备份到 {backup}", flush=True)
    close_panel(old / "frame-finger-settings-beta")
    wait_for_panel()
    run(sys.executable, str(rollback / "stage-frame-release.py"), "uninstall")
    try:
        install()
    except (OSError, subprocess.CalledProcessError):
        print("安装失败，正在恢复旧版。", file=sys.stderr, flush=True)
        if driver.exists() or manifest.exists():
            run(sys.executable, str(output / "stage-frame-release.py"), "uninstall")
        run(sys.executable, str(rollback / "stage-frame-release.py"), "stage", "--payload", str(rollback), *flags)
        raise


with os.fdopen(os.open(root.parent / ".frame-finger-one-click.lock", os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600), "a") as lock:
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        sys.exit("另一个一键安装正在运行。")
    _, target = verified_payload(output)
    current = json.loads(selection.read_text()).get("current") if selection.is_file() else None
    if current and not re.fullmatch(r"[0-9a-f]{64}", current):
        sys.exit("无法识别已安装版本。")
    if current == target and driver.exists() and manifest.is_file():
        _, installed = verified_payload(root / "releases" / current)
        registered_driver = driver / "bin/linuxarm64/driver_frame_finger_correction.so"
        if installed != target or not registered_driver.is_file() or (
            registered_driver.read_bytes() != (output / "driver_frame_finger_standalone.so").read_bytes()
        ):
            sys.exit("已安装版本的文件校验失败。")
        print("当前已经安装发布版，无需重复安装。")
        sys.exit(0)
    run("systemctl", "--user", "is-active", "--quiet", "steamvr.service")
    if driver.exists() or manifest.exists():
        if not current:
            sys.exit("发现未受管理的旧驱动。请先检查旧版安装。")
        upgrade(current)
    else:
        install()

print("安装完成。正在重启头显 SteamVR，串流会短暂断开。", flush=True)
try:
    run("systemctl", "--user", "restart", "--no-block", "steamvr.service")
except (OSError, subprocess.CalledProcessError):
    sys.exit("插件已安装。请在头显上手动重启 SteamVR。")
PY
[ "$auto" -eq 0 ] || exit 0
cd "$tmp/payload"
shift 2
sh ./install.sh "$@"
