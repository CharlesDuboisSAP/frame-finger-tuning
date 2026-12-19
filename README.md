# Frame Finger Tuning

**English** · [简体中文](README.zh.md) · [日本語](README.jp.md)

[Download v0.6.0 for Windows x64](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases/download/v0.6.0/FrameFingerTuning-0.6.0.exe) · [Releases](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases)

Frame Finger Tuning turns capacitive input from the standard Steam Frame controllers into continuous finger curl. Calibrate all ten fingers inside the headset, then use the same hand poses in supported PCVR games over Steam Link. You can also use the headset on its own.

Forked from [wassan0330/frame-finger-correction](https://github.com/wassan0330/frame-finger-correction). This edition builds on [SgZincanya/frame-finger-tuning at 52939fd](https://github.com/SgZincanya/frame-finger-tuning/tree/52939fdc35733182d1205a64240cadfd9cc5b42d). Independent community software, unaffiliated with Valve. The Windows executable is unsigned.

## What changed in 0.6.0

Use **Install / update** to update both the headset and PC, including the relay. Restart PC SteamVR if it was running. Your calibration is retained.

The [headset driver](src/curl/relay.rs) now sends fresh hand poses to the paired relay even when SteamVR Dashboard has focus. The PC uses capture timing to reduce jitter. The send rate updates about four times per second. 0 Hz means no valid frames, and a dash means statistics are unavailable.

If OpenVR returns InvalidHandle, the installer tries the headset’s local SteamVR pose file.

Toggle **Native fingers** in Quick calibration or Fine tuning to estimate index, middle, ring and pinky curl from incoming SteamVR joint rotations. The thumb keeps its own settings. Blue always shows raw capacitance. Green shows output. The smoothing slider also stabilizes thumb curl and spatial movement. Calibration, separation and smoothing still apply. Switch off to restore the previous groups. Both sources share calibration, so leave it unchanged for comparisons.

The **Smoothing** slider controls filtering and rebound suppression for every mapped finger on both hands. Start at 40%. Move right to reduce rebound on release, or left for faster regrips. At 0% both filters are bypassed. Raw meters and calibration samples remain unfiltered.

Setup works with sleeping controllers and an open dashboard.

The installer reuses valid hand poses. If OpenVR cannot supply all four poses, installation and pairing continue. Leave the headset app running. It retries in the background and switches from native hands to the configured mapping once the driver loads the poses. No reinstall is needed.

If the wait persists, select **Check version** on the PC, then copy the **Activity log**. The latest retry shows the OpenVR interface, affected hand and pose, error code and elapsed time.

## Finger smoothing

Tap or drag **Smoothing** at the bottom of Quick calibration or Fine tuning. The setting applies to both hands and saves on release.

- **0%** bypasses smoothing. Calibration and finger separation still apply. Blue bars show raw readings.
- **40%** is the default. The filter reduces jitter at rest and responds faster during movement.
- **100%** smooths the most and responds more slowly. Move left for less lag.

The headset filters each mapped finger and thumb position before generating the skeleton. Calibration samples, native fingers and the PC relay’s 100 Hz interpolation are unchanged. The [Rust implementation](src/curl/smoothing.rs) uses the One Euro approach inspired by [Roy Controller Finger Smoother](https://github.com/ShigemoriYuuya/roy-controller-finger-smoother/tree/6a57896f0f09611c76be835c1b159e6c5fd28917).

## Install once

1. Install SteamVR on Windows x64 for PCVR. If it has never run, complete its initial setup once so the runtime and configuration paths exist. You can then close it.
2. Connect the PC and Steam Frame to a trusted LAN. Follow [Valve's headset setup guide](https://partner.steamgames.com/doc/steamhardware/steamframe/setup) to enable SSH and set the password for `steamos`.
3. Run the **single EXE** from Releases. Select a headset address or enter its private IPv4 address. Multiple addresses can belong to one headset. Check the address and verify the SSH fingerprint before accepting a new host.
4. Enter the headset password and select **Install / update**. The installer checks installed components and pairing, updates the headset if necessary, pairs this PC and registers background sync. Headset SteamVR may restart, interrupting a stream. Standalone players can use **Headset only** instead.
5. Launch Steam Link on the headset. Close both dashboards and look for **Both hands synced** on the PC. You can close the PC window. Leave the headset app running and hide its dashboard.

![PC setup and sync status with example addresses](docs/desktop-en.png)

**Privacy.** Discovery uses local hostname resolution, Steam broadcast history and the last pairing. A suggested address is not proof of identity. Save login is optional and uses Windows Credential Manager for the selected address and host fingerprint. Use **Forget login** to delete it. Pairing uses a separate secret protected with Windows DPAPI. Do not share your installed data folder.

## Headset-only install (no Windows PC)

On the Steam Frame, open a terminal in Desktop Mode as the **normal headset user**, not root. You do not need the Windows EXE, Protontricks, SSH or development tools. These commands use the [ARM64 Release on this fork](https://github.com/CharlesDuboisSAP/frame-finger-tuning/releases/tag/arm64-v0.6.0-1); replace the tag in the commands if you choose a newer headset Release.

Check the prerequisites first:

```sh
uname -m
python3 --version
systemctl --user is-active steamvr.service
```

Expect `aarch64`, Python 3.11 or newer, and `active`. If SteamVR is inactive, start it with `systemctl --user start steamvr.service` and check again. Leave it running during installation. Paste the following **whole block** into the headset terminal; it stops if a download, checksum, extraction or installation fails:

```sh
(
  set -e
  mkdir -p "$HOME/Downloads/frame-finger-arm64-v0.6.0-1"
  cd "$HOME/Downloads/frame-finger-arm64-v0.6.0-1"
  url="https://github.com/CharlesDuboisSAP/frame-finger-tuning/releases/download/arm64-v0.6.0-1"
  curl -fL --retry 3 -o FrameFingerTuning-ARM64.tar.gz "$url/FrameFingerTuning-ARM64.tar.gz"
  curl -fL --retry 3 -o SHA256SUMS.txt "$url/SHA256SUMS.txt"
  sha256sum -c SHA256SUMS.txt
  mkdir -p extracted
  tar -xzf FrameFingerTuning-ARM64.tar.gz -C extracted
  cd extracted
  sh quick.sh install
)
```

The checksum should report `OK`; it checks the download against the checksum from the **same Release**, not the publisher's identity. Installation does **not** restart SteamVR. After you have closed VRChat and any other VR game or stream, restart **headset SteamVR only** and check registration:

```sh
systemctl --user restart steamvr.service
cd "$HOME/Downloads/frame-finger-arm64-v0.6.0-1/extracted"
sh quick.sh status
```

Look for `frame_finger_correction` in the status output. Open the headset tuning panel and calibrate the fingers; no PC-side relay is needed for standalone VRChat. To undo the headset installation later, close VR games, leave SteamVR running, and run `sh quick.sh uninstall` from the same extracted directory. Restart headset SteamVR afterward. This retains calibration; `off` only disables finger mapping, and `rollback` restores an earlier version if one exists.

## Calibrate in the headset

| Step | What to do |
| --- | --- |
| Open hand | Release the triggers and lift both thumbs. Prepare for 3 seconds, then hold still for 1.5 seconds. Retry measures only missed fingers on the same page. |
| Grip | Rest your thumbs on the usual controls, index fingers on triggers and middle fingers on grips. Keep ring fingers slightly higher and pinkies lower. Prepare for 2 seconds and hold a comfortable grip for 1.5 seconds. |
| Ring and pinky | The initial deadzone is 25%. Changing it to 10% in Fine tuning gives exactly 10%. Reapply the 25% preset anytime. If the fingers still move together, measure each one separately. |
| Fine tuning | Blue shows raw input. Gray marks the base deadzone, yellow the effective threshold and red full touch. Green shows output. Tap blue to edit the base, or use Max to recalibrate one finger. |

![Headset fine tuning with simulated readings](docs/headset-en.png)

Test a slow half-curl, then lift the thumb and move it between the rest, stick and buttons. Lifting opens the thumb while retaining the last side position until contact resumes. The three displayed zero offsets correspond to −16, −2 and +25 mm, respectively. These are virtual positions. The sensors cannot measure free-space motion.

## How it works

- **Headset input.** The C++ [finger bank](src/correction/frame-finger-bank.hpp) checks live controller identity and captures calibration ranges. During explicit zero calibration, fresh skeletal frames from the same hand can confirm stationary readings even if the scalar value has stopped changing.
- **Pose generation.** [Rust channels](src/curl/channels.rs) normalize each reading once with `clamp((raw − low) / (high − low), 0, 1)`. [Separation](src/curl/separation.rs) reduces leakage into the weaker channel. [Thumb tracking](src/curl/thumb.rs) estimates lateral position from three weighted regions and rotates the thumb root about its local Y axis. [Pose blending](src/curl/poses.rs) uses open and closed OpenVR references.
- **PCVR transport.** The [headset relay](scripts/auto-host.py) accepts a paired PC during a matching Steam Link session. TLS protects the stream. The [receiver](scripts/interpolate.rs) interpolates valid skeletons at a target of 100 Hz with an 18 ms buffer and stops using stale input after 75 ms. This rate is independent of sensor and game frame rates.
- **Registration.** With SteamVR running, [the installer](scripts/autostart.rs) uses OpenVR Applications. While closed, [offline registration](scripts/pc_config.rs) updates the app manifest list and its auto-launch entry. The driver is registered through SteamVR's `vrpathreg`.

## Compatibility and recovery

The app uses the available OpenVR interfaces and checks the live controller input. It does not compare SteamVR or headset OS versions. The activity log includes the last reported SteamVR version when copied. Updates to internal interfaces may affect tracking. Games that use button gestures or custom avatar bindings may show different hand poses.

- **No hand data?** Wake both controllers, hide the dashboards and check that sync is enabled. In **Activity log**, copy the session summary when reporting a problem. Include SteamVR versions, mode and steps to reproduce. Keep private logs and credentials out of issues.
- **Disable / Enable** keeps pairing and calibration. **Uninstall** removes driver registrations, this PC's pairing and the selected saved login, retaining only this fork’s calibration. It restarts headset SteamVR. Restart PC SteamVR if it was running. Removing the headset driver affects every PC using it.

## Build and test

On Linux ARM64, use Rust, a C++17 compiler, Python 3.11+, OpenSSL, Cairo, EGL, OpenGL, pkg-config, binutils and the SteamVR SDK. Set `STEAMVR_ROOT` and `OPENVR_HEADERS` if needed. Run `sh scripts/build-headset.sh` and copy the resulting ARM64 archive to the Windows checkout.

To build the headset archive **from your fork's source** without a Frame development environment or Windows PC, commit and push `.github/workflows/build-headset-release.yml` to your fork's default branch, then enable Actions on the fork. Open **Actions → Build and release headset ARM64 → Run workflow**, select your source branch, and enter a **new tag** such as `arm64-v0.6.0-1`. The workflow refuses existing tags and publishes `FrameFingerTuning-ARM64.tar.gz`, `SHA256SUMS.txt`, and `BUILD-PROVENANCE.txt` to a new Release **on the fork**. It requests `contents: write` for release publication; you need not change the fork's default permissions unless its policy blocks that request. If the build succeeds but release creation fails, check Settings → Actions → General → Workflow permissions; a new tag may already have been created, so use a different tag after resolving the error.

The GitHub-hosted ARM64 build uses the Valve OpenVR `v2.18.4` tag for build-time headers and the client library, and records the resolved commit in `BUILD-PROVENANCE.txt`. It runs the headset build tests and records source, build-input hashes and tool versions. This makes the build inspectable but does not prove binary safety, reproducibility or compatibility with a later SteamVR update. No device-specific files are uploaded. Follow the [headset-only installation commands](#headset-only-install-no-windows-pc) to download and install without a PC.

To remove a headset-only installation, close VR games and the tuning app, leave headset SteamVR running, and run `sh quick.sh uninstall` from the extracted archive as the normal Frame user. This removes its headset driver registration and installed release files, retaining this fork's calibration; it takes effect after the next headset SteamVR restart. `sh quick.sh rollback` instead restores a previous version when available. If this headset was also paired with a PC, use the app's one-click uninstall to remove the PC-side driver and pairing too.

On Windows x64, install Rust MSVC, Visual Studio C++ Build Tools and the Windows SDK. From the repository root run

```powershell
cargo fetch --locked
.\scripts\build-windows.ps1 -HeadsetPackage .\FrameFingerTuning-ARM64.tar.gz
```

The build runs tests and checks the embedded archive. Find the EXE under `build/windows/`. The older bootstrap script targets an upstream release. Use the build scripts above for this fork.

[MIT license](LICENSE) · [Attribution](NOTICE.md) · [OpenVR license](third_party/openvr-driver/LICENSE) · [Third-party notices](scripts/THIRD-PARTY-NOTICES.txt)
