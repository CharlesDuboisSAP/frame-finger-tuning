# Frame 指尖调校

[English](README.md) · **简体中文** · [日本語](README.jp.md)

[下载 Windows x64 单文件版 v0.5.8](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases/download/v0.5.8/FrameFingerTuning-0.5.8.exe) · [版本记录](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases)

通过 Steam Frame 原装手柄的电容信号控制十指连续弯曲。你可以在头显里校准，用于一体机游戏，也可以通过 Steam Link 将手骨同步到支持骨骼输入的 PCVR 游戏。

Forked from [wassan0330/frame-finger-correction](https://github.com/wassan0330/frame-finger-correction)。本版基于 [SgZincanya/frame-finger-tuning 的 52939fd](https://github.com/SgZincanya/frame-finger-tuning/tree/52939fdc35733182d1205a64240cadfd9cc5b42d) 继续开发。社区独立维护，与 Valve 无隶属关系。Windows 程序未签名。

## v0.5.9-test.3

[下载 Windows x64 单文件测试版](https://github.com/WhitefoxQAQ/frame-finger-tuning/raw/refs/tags/v0.5.9-test.3/FrameFingerTuning-0.5.9-test.3.exe) · [SHA-256](https://github.com/WhitefoxQAQ/frame-finger-tuning/blob/v0.5.9-test.3/SHA256SUMS.txt)

[Issue #2](https://github.com/WhitefoxQAQ/frame-finger-tuning/issues/2) · 如果双手参考姿态都返回 `InvalidHandle`，这个版本会尝试从头显自带的 SteamVR 文件恢复姿态。即使面板已显示 0.5.9，也请用新版 EXE 更新头显驱动。

在「快速校准」或「精细调节」打开 **四指原生输入**，食指、中指、无名指和小指的弯曲量由 SteamVR 原生关节旋转估算。蓝条始终显示原始电容，绿条显示输出。校准、分指和手指平滑仍然生效。拇指保持三路电容输入，弯曲和空间移动都使用同一套防抖。关闭后恢复之前的四指模式。两种输入共用校准，对比时请先保持校准不变。

底部的 **手指平滑** 同时控制双手所有映射手指的平滑与防抖。0% 直出，建议从 40% 开始。快速松开后若仍有回弹，可向右调高。如果回握跟手性不足，向左调低。蓝条与校准样本保持原始输入。

安装时手柄可以休眠，仪表板也可以保持打开。

安装程序优先复用有效的手骨参考姿态。如果 OpenVR 暂时无法提供左右手的张开和握拳姿态，安装和配对会继续。保持头显调校应用运行即可后台重试。等待期间使用原生手骨，驱动读到完整姿态后自动按原有设置映射，无需重装。

若一直显示等待，请在电脑点 **查询版本**，再复制 **执行日志**。最近一次重试会显示 OpenVR 接口、出错的手和姿态、错误码与耗时。

## 0.5.8 · 手指平滑

打开头显里的 **快速校准** 或 **精细调节**，在底部点击或拖动「手指平滑」。松开即保存，双手共用。使用此功能请通过 0.5.8 安装程序更新头显。

- **0%** 直接使用校准、分指修正后的输入，关闭手指平滑。要看未经校准的传感器读数，请看蓝条。
- **40%** 为默认值。手指静止时抑制抖动，快速动作时加快跟随。
- **100%** 平滑最强，响应也最慢。觉得动作跟手性不足时向左调。

平滑作用于开启映射的手指和拇指空间位置。校准采样、原生输入和 PC 同步的 100 Hz 插值保持不变。算法参考 [Roy Controller Finger Smoother](https://github.com/ShigemoriYuuya/roy-controller-finger-smoother/tree/6a57896f0f09611c76be835c1b159e6c5fd28917) 的 One Euro 思路，在头显端对每指目标量独立滤波，再计算手骨。

## 第一次使用

1. PCVR 用户先安装 Windows x64 版 SteamVR。全新环境请完成一次初始化，让 SteamVR 生成运行时与配置路径，随后可以关闭。
2. 电脑和头显连接同一可信局域网。按 [Valve 官方教程](https://partner.steamgames.com/doc/steamhardware/steamframe/setup) 打开头显 SSH，设置 `steamos` 密码。
3. 打开下载的 EXE，自动发现或手动填写头显内网 IPv4。多链路可能显示同一台头显的多个地址，选一个可用地址即可。第一次连接请核对主机指纹。
4. 输入密码，点 **一键安装**。程序会检查已安装的插件和配对，按需更新头显、重启头显 SteamVR、安装电脑驱动并配对。重启会中断串流。只玩一体机可选首页下方的「仅管理头显」。
5. 在头显打开 Steam Link。收起两端面板，电脑显示「双手同步中」即可进入游戏。电脑窗口可关闭，头显调校应用请保持运行。

![电脑调校中心，图中为示例地址](docs/desktop-zh.png)

**凭据和隐私**　自动发现使用本地名称解析、Steam 广播历史和上次配对地址。候选地址需要本人核对。「保存凭据」默认关闭，开启后通过 Windows 凭据管理器按地址保存并核对主机指纹。点「忘记凭据」删除。自动同步使用独立的配对信息，由 Windows DPAPI 保护。

## 头显校准

| 步骤 | 操作 |
| --- | --- |
| 张手归零 | 松开扳机，抬起拇指，放松张手。准备 3 秒，保持 1.5 秒。在同一快速校准页重试时，只补测未通过的手指。 |
| 握紧校准 | 拇指贴常用位置，食指贴扳机，中指贴握把。无名指稍靠上，小指稍靠下。准备 2 秒，自然握住 1.5 秒。 |
| 分指校准 | 无名指和小指的初始死区为 25%。在精细调节中改为 10%，就按 10% 生效。可随时重新应用 25% 预设。如果两指仍然跟动，分别单弯两指进行实测修正。 |
| 精细调节 | 蓝条是原始值，灰线是基础死区，黄线是当前生效死区，红线是满触，绿条是输出。点蓝条调整基础死区，点「满触」可单独重测一指。 |

![头显精细调节，读数为演示](docs/headset-zh.png)

试着让食指、中指停留在半弯，再让拇指依次轻触拇指托、摇杆和按键区。拇指悬空会伸直，左右位置保留到下一次有效接触。三个 0 mm 对应虚拟基准 −16、−2、+25 mm。电容只能估计接触区，无法追踪空中的真实三维位置。

## 技术实现

- **采样与归零**　头显端的 [C++ 校准模块](src/correction/frame-finger-bank.hpp) 验证手柄身份并管理每指校准范围。归零期间即使电容值不再变化，也可通过同手持续更新的骨骼帧确认静止读数。
- **手骨生成**　[Rust 输入通道](src/curl/channels.rs) 将原始值减去零点，再除以有效行程并限制在 0–1。[分指算法](src/curl/separation.rs) 按方向扣除较弱通道中的串扰。[拇指算法](src/curl/thumb.rs) 融合三路信号，绕拇指根部局部 Y 轴进行侧展，再通过 [参考姿态插值](src/curl/poses.rs) 生成手骨。
- **串流**　[头显同步服务](scripts/auto-host.py) 在匹配的 Steam Link 会话中向配对电脑提供 TLS 手骨流。[接收器](scripts/interpolate.rs) 用 12 ms 缓冲进行 100 Hz 目标插值，超过 75 ms 未收到新数据时停止沿用旧帧。输出频率与硬件采样率、游戏帧率不同。
- **注册**　运行时通过 [OpenVR Applications](scripts/autostart.rs) 注册同步程序。关闭时通过 [配置模块](scripts/pc_config.rs) 更新清单列表及本应用自启项。驱动由 SteamVR 的 `vrpathreg` 注册。

## 兼容性与恢复

程序直接使用可用的 OpenVR 接口并检查手柄实时输入，不比对 SteamVR 或头显系统版本。复制执行日志时会附上最近一次运行的 SteamVR 版本号，供排查使用。内部接口变化可能影响追踪。仅通过按键判断手势的游戏或部分模型可能显示不同的手势。

- 没有数据时请唤醒手柄、收起面板、确认同步已启用。反馈问题可复制「执行日志」摘要，说明版本、模式和复现步骤。不要上传原始日志、密码或配对文件。
- 「一键禁用」保留配对和校准，「一键启用」恢复使用。「一键卸载」移除双端驱动注册、本机配对及所选地址凭据，仅保留本项目的头显校准。头显 SteamVR 会重启，电脑 SteamVR 如在运行也需重启。卸载头显驱动会影响连接该设备的其他电脑。

## 构建和测试

在 Linux ARM64 环境准备 Rust、C++17、Python 3.11+、OpenSSL、Cairo、EGL、OpenGL、pkg-config、binutils 和 SteamVR SDK。根据需要设置 `STEAMVR_ROOT`、`OPENVR_HEADERS`，执行 `sh scripts/build-headset.sh`。将生成的 ARM64 压缩包复制到 Windows 源码根目录。

Windows x64 需要 Rust MSVC、Visual Studio C++ 构建工具和 Windows SDK。运行以下命令，输出位于 `build/windows/`。

```powershell
cargo fetch --locked
.\scripts\build-windows.ps1 -HeadsetPackage .\FrameFingerTuning-ARM64.tar.gz
```

[MIT 许可](LICENSE) · [项目来源](NOTICE.md) · [OpenVR 许可](third_party/openvr-driver/LICENSE) · [第三方声明](scripts/THIRD-PARTY-NOTICES.txt)
