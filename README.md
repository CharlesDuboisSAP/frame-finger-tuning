# Frame Finger Tuning

**English** · [简体中文](README.zh.md) · [日本語](README.jp.md)

[Download v0.5.4 for Windows x64](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases/download/v0.5.4/FrameFingerTuning-0.5.4.exe) · [Releases](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases)

Frame Finger Tuning turns capacitive input from the standard Steam Frame controllers into continuous finger curl. Calibrate all ten fingers inside the headset, then use the same hand poses in supported PCVR games over Steam Link. You can also use the headset on its own.

Forked from [wassan0330/frame-finger-correction](https://github.com/wassan0330/frame-finger-correction). This edition builds on [SgZincanya/frame-finger-tuning at 52939fd](https://github.com/SgZincanya/frame-finger-tuning/tree/52939fdc35733182d1205a64240cadfd9cc5b42d). Independent community software, unaffiliated with Valve. The Windows executable is unsigned.

## What's new in 0.5.4

- Setup no longer compares SteamVR or headset OS versions. Runtime interface and startup checks remain in place.
- Install / update skips installation and restart when both sides match the bundled build and driver registration, auto-launch and pairing are intact. This check works offline.
- Setup replaces old or partial installations in the standard location shared by frame-finger-correction and frame-finger-tuning. It keeps personal calibration from this fork and discards upstream settings. If staging or registration fails, it attempts to restore the previous files. After a successful installation the old driver is removed.
- Uninstall retains calibration only for this fork. Removing either upstream plugin clears its settings. Unrecognized installations start with fresh settings.
- Copy the Activity log for troubleshooting. It includes PC and headset operations, exit codes and timings. It excludes raw shell output, addresses and credentials. Some checks normally return a nonzero code, such as pgrep returning 1 when no stream is running.

## Install once

1. Install SteamVR on Windows x64 for PCVR. If it has never run, complete its initial setup once so the runtime and configuration paths exist. You can then close it.
2. Connect the PC and Steam Frame to a trusted LAN. Follow [Valve's headset setup guide](https://partner.steamgames.com/doc/steamhardware/steamframe/setup) to enable SSH and set the password for `steamos`. Start headset SteamVR, wake both controllers and hide the dashboard.
3. Run the **single EXE** from Releases. Select a headset address or enter its private IPv4 address. Multiple addresses can belong to one headset. Check the address and verify the SSH fingerprint before accepting a new host.
4. Enter the headset password and select **Install / update**. The installer checks installed components and pairing, updates the headset if necessary, pairs this PC and registers background sync. Headset SteamVR may restart, interrupting a stream. Standalone players can use **Headset only** instead.
5. Launch Steam Link on the headset. Close both dashboards and look for **Both hands synced** on the PC. You can close the PC window. Leave the headset app running and hide its dashboard.

![PC setup and sync status with example addresses](docs/desktop-en.png)

**Privacy.** Discovery uses local hostname resolution, Steam broadcast history and the last pairing. A suggested address is not proof of identity. Save login is optional and uses Windows Credential Manager for the selected address and host fingerprint. Use **Forget login** to delete it. Pairing uses a separate secret protected with Windows DPAPI. Do not share your installed data folder.

## Calibrate in the headset

| Step | What to do |
| --- | --- |
| Open hand | Release the triggers and lift both thumbs. Prepare for 3 seconds, then hold still for 1.5 seconds. Retry measures only missed fingers on the same page. |
| Grip | Rest your thumbs on the usual controls, index fingers on triggers and middle fingers on grips. Keep ring fingers slightly higher and pinkies lower. Prepare for 2 seconds and hold a comfortable grip for 1.5 seconds. |
| Ring and pinky | If the resting finger still curls, measure ring alone with pinky clear, then pinky alone with ring clear. Each hand must pass both steps. Measured correction replaces the simple 25% deadzone. |
| Fine tuning | Blue shows raw input. Gray marks the base deadzone, yellow the effective threshold and red full touch. Green shows output. Tap blue to edit the base, or use Max to recalibrate one finger. |

![Headset fine tuning with simulated readings](docs/headset-en.png)

Test a slow half-curl, then lift the thumb and move it between the rest, stick and buttons. Lifting opens the thumb while retaining the last side position until contact resumes. The three displayed zero offsets correspond to −16, −2 and +25 mm, respectively. These are virtual positions. The sensors cannot measure free-space motion.

## How it works

- **Headset input.** The C++ [finger bank](src/correction/frame-finger-bank.hpp) checks live controller identity and captures calibration ranges. During explicit zero calibration, fresh skeletal frames from the same hand can confirm stationary readings even if the scalar value has stopped changing.
- **Pose generation.** [Rust channels](src/curl/channels.rs) normalize each reading once with `clamp((raw − low) / (high − low), 0, 1)`. [Separation](src/curl/separation.rs) reduces leakage into the weaker channel. [Thumb tracking](src/curl/thumb.rs) estimates lateral position from three weighted regions and rotates the thumb root about its local Y axis. [Pose blending](src/curl/poses.rs) uses open and closed OpenVR references.
- **PCVR transport.** The [headset relay](scripts/auto-host.py) accepts a paired PC during a matching Steam Link session. TLS protects the stream. The [receiver](scripts/interpolate.rs) interpolates valid skeletons at a target of 100 Hz with a 12 ms buffer and stops using stale input after 75 ms. This rate is independent of sensor and game frame rates.
- **Registration.** With SteamVR running, [the installer](scripts/autostart.rs) uses OpenVR Applications. While closed, [offline registration](scripts/pc_config.rs) updates the app manifest list and its auto-launch entry. The driver is registered through SteamVR's `vrpathreg`.

## Compatibility and recovery

SteamVR **2.19.7** is the build recorded in [compatibility.tsv](compatibility.tsv). Users have reported success on other 2.19.x builds. Unknown builds show a warning and still run compatibility checks. This project uses internal runtime interfaces, so a SteamVR update can break it. Games must use the supported skeletal input range. Button-only gestures and some avatar bindings may look different.

- **No hand data?** Wake both controllers, hide the dashboards and check that sync is enabled. In **Activity log**, copy the session summary when reporting a problem. Include SteamVR versions, mode and steps to reproduce. Keep private logs and credentials out of issues.
- **Disable / Enable** keeps pairing and calibration. **Uninstall** removes driver registrations, this PC's pairing and the selected saved login, retaining only this fork’s calibration. It restarts headset SteamVR. Restart PC SteamVR if it was running. Removing the headset driver affects every PC using it.

## Build and test

On Linux ARM64, use Rust, a C++17 compiler, Python 3.11+, OpenSSL, Cairo, EGL, OpenGL, pkg-config, binutils and the SteamVR SDK. Set `STEAMVR_ROOT` and `OPENVR_HEADERS` if needed. Run `sh scripts/build-headset.sh` and copy the resulting ARM64 archive to the Windows checkout.

On Windows x64, install Rust MSVC, Visual Studio C++ Build Tools and the Windows SDK. From the repository root run

```powershell
cargo fetch --locked
.\scripts\build-windows.ps1 -HeadsetPackage .\FrameFingerTuning-ARM64.tar.gz
```

The build runs tests and checks the embedded archive. Find the EXE under `build/windows/`. The older bootstrap script targets an upstream release. Use the build scripts above for this fork.

**Testing for 0.5.4** 46 Rust tests and 20 Python tests passed. Simulated upgrades from 0.5.1, 0.5.2 and 0.5.3 preserved all eight calibration and settings files. Migration and restart on a physical headset have not been verified for this release.

[MIT license](LICENSE) · [Attribution](NOTICE.md) · [OpenVR license](third_party/openvr-driver/LICENSE) · [Third-party notices](scripts/THIRD-PARTY-NOTICES.txt)
