# Frame 指尖调校

[English](README.md) · **简体中文** · [日本語](README.jp.md)

[下载 Windows x64 单文件版 v0.5.4](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases/download/v0.5.4/FrameFingerTuning-0.5.4.exe) · [版本记录](https://github.com/WhitefoxQAQ/frame-finger-tuning/releases)

通过 Steam Frame 原装手柄的电容信号控制十指连续弯曲。你可以在头显里校准，用于一体机游戏，也可以通过 Steam Link 将手骨同步到支持骨骼输入的 PCVR 游戏。

Forked from [wassan0330/frame-finger-correction](https://github.com/wassan0330/frame-finger-correction)。本版基于 [SgZincanya/frame-finger-tuning 的 52939fd](https://github.com/SgZincanya/frame-finger-tuning/tree/52939fdc35733182d1205a64240cadfd9cc5b42d) 继续开发。社区独立维护，与 Valve 无隶属关系。Windows 程序未签名。

## 0.5.4 更新

- 安装不再比对 SteamVR 或头显系统版本。启动后仍检查实际接口、面板和手骨连接。
- 选择「一键安装」后，若 PC 和头显与当前安装包相符，驱动注册、自启和配对也齐全，就跳过安装和重启。无需联网检查 GitHub。
- 安装程序识别 frame-finger-correction 和 frame-finger-tuning 共用的标准目录。旧版或残留文件会先移出，再安装新版。保留本项目的个人校准，不导入上游旧版配置。写入或注册失败时尝试恢复旧文件。成功安装后不保留旧驱动。
- 卸载时仅保留本项目的校准。直接卸载两个上游插件会清除其旧设置。安装来源无法确认时使用全新配置。
- 遇到问题请打开「执行日志」并复制。日志列出 PC 和头显命令、退出码及耗时，省略原始终端输出、IP 和凭据。查询命令可能正常返回非零退出码，例如没有串流时 pgrep 返回 1。

## 第一次使用

1. PCVR 用户先安装 Windows x64 版 SteamVR。全新环境请完成一次初始化，让 SteamVR 生成运行时与配置路径，随后可以关闭。
2. 电脑和头显连接同一可信局域网。按 [Valve 官方教程](https://partner.steamgames.com/doc/steamhardware/steamframe/setup) 打开头显 SSH，设置 `steamos` 密码。启动头显 SteamVR，唤醒左右手柄，收起面板。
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
| 分指校准 | 如果两指仍然跟动，先单独弯无名指，小指完全离开，再交换。每只手两步都通过后，实测修正取代简易模式的 25% 死区。 |
| 精细调节 | 蓝条是原始值，灰线是基础死区，黄线是当前生效死区，红线是满触，绿条是输出。点蓝条调整基础死区，点「满触」可单独重测一指。 |

![头显精细调节，读数为演示](docs/headset-zh.png)

试着让食指、中指停留在半弯，再让拇指依次轻触拇指托、摇杆和按键区。拇指悬空会伸直，左右位置保留到下一次有效接触。三个 0 mm 对应虚拟基准 −16、−2、+25 mm。电容只能估计接触区，无法追踪空中的真实三维位置。

## 技术实现

- **采样与归零**　头显端的 [C++ 校准模块](src/correction/frame-finger-bank.hpp) 验证手柄身份并管理每指校准范围。归零期间即使电容值不再变化，也可通过同手持续更新的骨骼帧确认静止读数。
- **手骨生成**　[Rust 输入通道](src/curl/channels.rs) 将原始值减去零点，再除以有效行程并限制在 0–1。[分指算法](src/curl/separation.rs) 按方向扣除较弱通道中的串扰。[拇指算法](src/curl/thumb.rs) 融合三路信号，绕拇指根部局部 Y 轴进行侧展，再通过 [参考姿态插值](src/curl/poses.rs) 生成手骨。
- **串流**　[头显同步服务](scripts/auto-host.py) 在匹配的 Steam Link 会话中向配对电脑提供 TLS 手骨流。[接收器](scripts/interpolate.rs) 用 12 ms 缓冲进行 100 Hz 目标插值，超过 75 ms 未收到新数据时停止沿用旧帧。输出频率与硬件采样率、游戏帧率不同。
- **注册**　运行时通过 [OpenVR Applications](scripts/autostart.rs) 注册同步程序。关闭时通过 [配置模块](scripts/pc_config.rs) 更新清单列表及本应用自启项。驱动由 SteamVR 的 `vrpathreg` 注册。

## 兼容性与恢复

[构建清单](compatibility.tsv) 已核验 SteamVR **2.19.7**，其他部分 2.19.x 版本有用户反馈可用。未知构建会提示并继续校验。应用依赖部分内部接口，SteamVR 更新后可能失效。仅以按键判断手势的游戏或部分模型可能看不到相同动作。

- 没有数据时请唤醒手柄、收起面板、确认同步已启用。反馈问题可复制「执行日志」摘要，说明版本、模式和复现步骤。不要上传原始日志、密码或配对文件。
- 「一键禁用」保留配对和校准，「一键启用」恢复使用。「一键卸载」移除双端驱动注册、本机配对及所选地址凭据，仅保留本项目的头显校准。头显 SteamVR 会重启，电脑 SteamVR 如在运行也需重启。卸载头显驱动会影响连接该设备的其他电脑。

## 构建和测试

在 Linux ARM64 环境准备 Rust、C++17、Python 3.11+、OpenSSL、Cairo、EGL、OpenGL、pkg-config、binutils 和 SteamVR SDK。根据需要设置 `STEAMVR_ROOT`、`OPENVR_HEADERS`，执行 `sh scripts/build-headset.sh`。将生成的 ARM64 压缩包复制到 Windows 源码根目录。

Windows x64 需要 Rust MSVC、Visual Studio C++ 构建工具和 Windows SDK。运行以下命令，输出位于 `build/windows/`。

```powershell
cargo fetch --locked
.\scripts\build-windows.ps1 -HeadsetPackage .\FrameFingerTuning-ARM64.tar.gz
```

**0.5.4 测试情况**　46 项 Rust 测试和 20 项 Python 测试通过。分别模拟从 0.5.1、0.5.2 和 0.5.3 升级，8 个校准和设置文件的哈希均保持一致。本版迁移与重启流程尚未在头显实机上验证。

[MIT 许可](LICENSE) · [项目来源](NOTICE.md) · [OpenVR 许可](third_party/openvr-driver/LICENSE) · [第三方声明](scripts/THIRD-PARTY-NOTICES.txt)
