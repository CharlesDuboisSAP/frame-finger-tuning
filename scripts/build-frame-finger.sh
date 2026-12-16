#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
curl_flags=
curl_libs=
if [ "${FRAME_CURL:-0}" = 1 ]; then
  mkdir -p build
  curl_flags="-DFRAME_CURL"
  if [ ! -f build/libframecurl.a ] || [ "${CURL_CROSS:-0}" != 1 ]; then
    rustc --edition 2021 --crate-type staticlib -C panic=abort -C opt-level=3 -C relocation-model=pic -C codegen-units=1 src/curl/lib.rs -o build/libframecurl.a
  fi
  curl_libs="build/libframecurl.a -lcrypto -lm -Wl,-z,defs -Wl,--exclude-libs,ALL"
fi
sdk=${STEAMVR_ROOT:-/opt/steamvr}
headers=${OPENVR_HEADERS:-$sdk/tools/hellovr_vulkan_linux/src/openvr/headers}
out=${1:-build/frame-finger}
mkdir -p "$out"
release_flag=
if [ "${FRAME_FINGER_RELEASE:-0}" = 1 ]; then release_flag=-DFRAME_FINGER_RELEASE; fi
compat_ui_flag=
if [ "${FRAME_COMPAT_OBSERVATION_UI:-0}" = 1 ]; then
  if [ "${FRAME_COMPAT_STRUCTURAL_AUDIT:-0}" != 1 ]; then
    echo "FRAME_COMPAT_OBSERVATION_UI requires FRAME_COMPAT_STRUCTURAL_AUDIT=1" >&2
    exit 2
  fi
  compat_ui_flag=-DFRAME_COMPAT_OBSERVATION_UI
fi
g++ $curl_flags $release_flag $compat_ui_flag -std=c++17 -O2 -Wall -Wextra -Werror -pthread -DFRAME_UI_ALL_FINGERS_BETA \
  -I"$headers" src/diagnostics/frame-finger-settings-overlay.cpp \
  $(pkg-config --cflags --libs cairo egl gl) -L"$sdk/bin/linuxarm64" -lopenvr_api \
  -o "$out/frame-finger-settings-beta"
runtime_flag=
if [ "${FRAME_FINGER_RUNTIME:-legacy}" = november-beta ]; then
  runtime_flag=-DFRAME_NOV_BETA_CANDIDATE
elif [ "${FRAME_FINGER_RUNTIME:-legacy}" != legacy ]; then
  echo "Unknown runtime profile" >&2
  exit 2
fi
audit_flag=
# Opt-in until verified on device: read-only structural audit of unknown
# SteamVR builds plus a diagnostic classifier line on known builds.
if [ "${FRAME_COMPAT_STRUCTURAL_AUDIT:-0}" = 1 ]; then audit_flag=-DFRAME_COMPAT_STRUCTURAL_AUDIT; fi
g++ $curl_flags $release_flag $runtime_flag $audit_flag $compat_ui_flag -std=c++17 -O2 -Wall -Wextra -Werror -pthread -fPIC -shared \
  -DFRAME_SCALAR_ALL_FINGERS_BETA -DFRAME_SCALAR_CONTINUOUS_SHADOW \
  -DFRAME_SCALAR_CANDIDATE_SHADOW -DFRAME_SCALAR_OFF_VTABLE_PROBE \
  -DFRAME_SCALAR_STANDALONE_BETA -Wl,-z,nodelete \
  src/diagnostics/frame-scalar-audit-driver.cpp $curl_libs -ldl -o "$out/driver_frame_finger_standalone.so"

if [ -n "$release_flag" ]; then
  g++ -std=c++17 -O2 -Wall -Wextra -Werror -I"$headers" \
    src/diagnostics/frame-release-dashboard.cpp -L"$sdk/bin/linuxarm64" -lopenvr_api \
    -o "$out/frame-release-dashboard"
fi
