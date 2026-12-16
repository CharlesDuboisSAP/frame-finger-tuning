//! Password authentication for the foreground control panel. No password is
//! passed to a process, embedded in a command, or included in a UI event.
use super::{
    credentials::{self, Secret},
    language::tr,
    *,
};
use russh::{
    client,
    keys::{self, HashAlg, PublicKeyOrCertificate},
    ChannelMsg,
};
use std::{
    sync::{mpsc::Sender, Arc, OnceLock},
    time::Duration,
};
#[cfg(not(test))]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO,
};
use zeroize::Zeroizing;
pub const USER: &str = "steamos";
pub const GUIDE: &str = "https://partner.steamgames.com/doc/steamhardware/steamframe/setup";
pub const INVALID: &str = "请填写头显的局域网 IPv4 地址。";
const CONNECT: &str = "无法连接头显。请检查 IP、网络和头显 SSH 设置。";
const AUTH: &str = "登录失败。请检查头显用户密码，或重新输入后再试。";
const TRUST: &str = "主机指纹不匹配或未获确认，已停止登录。";
const PC: &str = "未能读取 SteamVR 安装路径或配置，请确认电脑已安装并初始化 SteamVR。";
const REMOTE: &str = "头显操作失败，请检查 SSH 和 SteamVR 状态。";
const TIMEOUT: &str = "等待头显响应超时，请先查询安装状态。";
const PAIR: &str = "配对未完成。请检查两端 SteamVR，重新点击安装。";
const DRIVER: &str = "电脑驱动更新失败。请退出游戏并检查 SteamVR 状态。";
const LOCAL: &str = "电脑自动同步注册失败，请检查 SteamVR 配置及文件权限。";
const VAULT: &str = "无法访问 Windows 凭据管理器。";
const MANAGER: &str = include_str!("manage-head.py");
type Result<T> = std::result::Result<T, &'static str>;
pub enum Event {
    Step(&'static str),
    Version(String, bool),
    Done(Result<&'static str>),
}
fn step(tx: &Sender<Event>, stage: &'static str) {
    let _ = tx.send(Event::Step(stage));
}
fn confirm(text: &str) -> bool {
    #[cfg(test)]
    {
        let _ = text;
        false
    }
    #[cfg(not(test))]
    {
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                w(text).as_ptr(),
                w(tr("Frame 指尖调校")).as_ptr(),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            ) == IDYES
        }
    }
}
struct Host {
    ip: Ipv4Addr,
    pin: Option<String>,
    fingerprint: Arc<OnceLock<String>>,
    rejected: Arc<OnceLock<bool>>,
}
impl client::Handler for Host {
    type Error = russh::Error;
    async fn check_server_key(
        &mut self,
        server: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = server else {
            return Ok(false);
        };
        let fp = key.fingerprint(HashAlg::Sha256).to_string();
        #[cfg(test)]
        eprintln!("Checking server identity");
        let known = keys::check_known_hosts(&self.ip.to_string(), 22, key);
        let trusted = match (&self.pin, known) {
            (_, Err(_)) => false,
            (Some(pin), _) => pin == &fp,
            (None, Ok(true)) => true,
            (None, Ok(false)) => confirm(&format!(
                "{}\n\n{}@{}\n{}\n\n{}",
                tr("首次连接，请核对头显的 SSH 指纹。"),
                USER,
                self.ip,
                fp,
                tr("仅在确认是自己的头显后继续。")
            )),
        };
        if trusted {
            let _ = self.fingerprint.set(fp);
        } else {
            let _ = self.rejected.set(true);
        }
        Ok(trusted)
    }
}
struct Connection {
    session: client::Handle<Host>,
    fingerprint: String,
}
impl Connection {
    async fn login(ip: Ipv4Addr, pin: Option<String>, password: &str) -> Result<Self> {
        if password.is_empty() || password.contains('\0') {
            return Err("请输入头显 SSH 密码。");
        }
        let fingerprint = Arc::new(OnceLock::new());
        let rejected = Arc::new(OnceLock::new());
        let handler = Host {
            ip,
            pin,
            fingerprint: fingerprint.clone(),
            rejected: rejected.clone(),
        };
        let socket = tokio::time::timeout(
            Duration::from_secs(8),
            tokio::net::TcpStream::connect((ip, 22)),
        )
        .await
        .map_err(|_| CONNECT)?
        .map_err(|_| CONNECT)?;
        let _ = socket.set_nodelay(true);
        #[cfg(test)]
        eprintln!("Connected to selected headset, negotiating SSH");
        let config = client::Config {
            inactivity_timeout: Some(Duration::from_secs(240)),
            ..Default::default()
        };
        let mut session = tokio::time::timeout(
            Duration::from_secs(30),
            client::connect_stream(Arc::new(config), socket, handler),
        )
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_err| {
            #[cfg(test)]
            eprintln!(
                "SSH protocol error category {:?}",
                std::mem::discriminant(&_err)
            );
            if rejected.get().is_some() {
                TRUST
            } else {
                CONNECT
            }
        })?;
        let fp = fingerprint.get().ok_or(TRUST)?.clone();
        let auth = tokio::time::timeout(
            Duration::from_secs(14),
            session.authenticate_password(USER, password),
        )
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| AUTH)?;
        if !auth.success() {
            return Err(AUTH);
        }
        Ok(Self {
            session,
            fingerprint: fp,
        })
    }
    async fn request(&self, command: String, input: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        tokio::time::timeout(Duration::from_secs(230), async {
            let mut channel = self
                .session
                .channel_open_session()
                .await
                .map_err(|_| REMOTE)?;
            channel.exec(true, command).await.map_err(|_| REMOTE)?;
            if !input.is_empty() {
                channel.data(input).await.map_err(|_| REMOTE)?;
            }
            channel.eof().await.map_err(|_| REMOTE)?;
            let mut out = Zeroizing::new(Vec::new());
            let mut success = false;
            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { data } => {
                        if out.len() + data.len() > 32768 {
                            return Err(REMOTE);
                        }
                        out.extend_from_slice(&data);
                    }
                    ChannelMsg::ExitStatus { exit_status } => success = exit_status == 0,
                    ChannelMsg::Failure => return Err(REMOTE),
                    ChannelMsg::Close => break,
                    _ => (),
                }
            }
            if !success {
                return Err(REMOTE);
            }
            Ok(out)
        })
        .await
        .map_err(|_| TIMEOUT)?
    }
    async fn manage(&self, op: &str, approved: bool) -> Result<serde_json::Value> {
        if !matches!(op, "query" | "install" | "disable" | "enable" | "uninstall") {
            return Err(REMOTE);
        }
        let cmd = format!(
            "python3 -c '{}' {} {} {}",
            MANAGER.replace('\'', "'\\''"),
            op,
            if approved { "confirmed" } else { "normal" },
            env!("FRAME_SHA")
        );
        let body = if matches!(op, "query" | "disable") {
            &[][..]
        } else {
            PAYLOAD
        };
        let data = self.request(cmd, body).await?;
        let info: serde_json::Value = serde_json::from_slice(&data).map_err(|_| REMOTE)?;
        if let Some(code) = info["error"].as_str() {
            return Err(problem(code));
        }
        if valid_version(&info).is_none() {
            return Err(REMOTE);
        }
        Ok(info)
    }
}
fn valid_version(v: &serde_json::Value) -> Option<&str> {
    let n = v["version"].as_str()?;
    (matches!(n, "unknown" | "none")
        || (n.split('.').count() == 3
            && n.split('.')
                .all(|x| !x.is_empty() && x.len() <= 3 && x.bytes().all(|b| b.is_ascii_digit()))))
    .then_some(n)
}
fn report(tx: &Sender<Event>, v: &serde_json::Value) {
    if let Some(n) = valid_version(v) {
        let _ = tx.send(Event::Version(n.into(), v["disabled"] == true));
    }
}
fn problem(code: &str) -> &'static str {
    match code {
        "stream" => "检测到新的串流连接，已停止操作，请重试。",
        "reference" => "请唤醒两个手柄并收起头显面板，再次点击安装。",
        "device" => "请确认所选设备是 Steam Frame。",
        "busy" => "头显调校面板仍在运行，请退出后重试。",
        "start" => "无法启动头显 SteamVR，请在头显上启动后重试。",
        "restart" | "verify" | "dashboard" => "头显已写入，但启动验证未通过，请检查头显 SteamVR。",
        "newer" => "头显版本较新，已阻止降级。",
        "invalid" | "incomplete" => "头显安装不完整或版本无法验证，已保留现有文件。",
        "absent" => "未安装头显驱动，请先点击一键安装。",
        "timeout" => TIMEOUT,
        "remove" => "头显卸载未完成，请检查面板是否已退出。",
        "archive" => "内嵌安装包校验失败。",
        _ => REMOTE,
    }
}
fn remove_local() -> Result<()> {
    let dir = pc_dir().map_err(|_| LOCAL)?;
    autostart::manifest("disable").map_err(|_| LOCAL)?;
    pc_setup(true).map_err(|_| DRIVER)?;
    for n in ["peer.bin", "framecurl-auto.vrmanifest", "auto.enabled"] {
        let file = dir.join(n);
        if file.exists() {
            fs::remove_file(file).map_err(|_| LOCAL)?;
        }
    }
    let rx = dir.join("FrameCurlAuto.exe");
    if fs::read(&rx).ok().as_deref() == Some(include_bytes!(env!("FRAME_AUTO"))) {
        for _ in 0..20 {
            if fs::remove_file(&rx).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Ok(())
}
pub struct Login {
    pub ip: Ipv4Addr,
    pub pw: Secret,
    pub save: bool,
    pub use_saved: bool,
}
pub fn run(action: &str, login: Login, tx: &Sender<Event>) -> Result<&'static str> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| CONNECT)?;
    runtime.block_on(work(action, login, tx))
}
async fn work(action: &str, mut login: Login, tx: &Sender<Event>) -> Result<&'static str> {
    let ip = login.ip;
    let name = credentials::target(USER, ip);
    let saved = credentials::load(&name).map_err(|_| VAULT)?;
    let pin = saved.as_ref().map(|v| v.fingerprint.clone());
    let typed = !login.pw.is_empty();
    if !typed && login.use_saved {
        login.pw = saved.ok_or("请输入头显 SSH 密码。")?.password;
    }
    step(tx, "正在连接头显并校验指纹…");
    let connection = Connection::login(ip, pin, &login.pw).await?;
    step(tx, "正在检查头显版本和安装状态…");
    let before = connection.manage("query", false).await?;
    #[cfg(test)]
    if action == "query" {
        let reply=connection.request("python3 -c 'import hashlib,sys; print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest())'".into(),PAYLOAD).await?;
        assert_eq!(
            std::str::from_utf8(&reply).unwrap().trim(),
            env!("FRAME_SHA")
        );
        println!("Verified embedded payload transport without writing files");
    }
    report(tx, &before);
    if typed && login.save && action != "uninstall" {
        credentials::save(&name, USER, &connection.fingerprint, &login.pw).map_err(|_| VAULT)?;
        step(tx, "凭据已保存到当前 Windows 账户。")
    }
    drop(login);
    if action == "query" {
        return Ok(if before["version"] == "none" {
            "头显未安装，可直接点击一键安装。"
        } else if before["disabled"] == true {
            "头显驱动已禁用。"
        } else if before["running"] == true {
            "头显驱动与面板运行正常。"
        } else {
            "已安装，头显面板未运行。"
        });
    }
    let both = matches!(action, "install" | "disable" | "enable" | "uninstall");
    let mut pc_live = false;
    if both {
        step(tx, "正在检查电脑 SteamVR…");
        pc_live = pc_config::running().map_err(|_| PC)?;
        if matches!(action, "install" | "enable") {
            step(
                tx,
                if pc_live {
                    "电脑 SteamVR 正在运行，安装完成后请重启。"
                } else {
                    "电脑 SteamVR 已关闭，将直接安装并登记自动启动。"
                },
            );
        }
        autostart::manifest("check").map_err(|_| PC)?;
    }
    let op = match action {
        "frame_install" => "install",
        "frame_remove" => "uninstall",
        a => a,
    };
    let mut approved = false;
    if before["stream"] == true && !matches!(action, "uninstall" | "frame_remove") {
        approved = confirm(tr(
            "当前正在串流。继续可能中断手骨同步或重启头显 SteamVR，是否继续？",
        ));
        if !approved {
            return Err("已取消，设备设置未变更。");
        }
    }
    if matches!(action, "uninstall" | "frame_remove") {
        approved = true;
    }
    step(
        tx,
        match op {
            "disable" => "正在禁用头显调校…",
            "uninstall" => "正在卸载头显驱动并重启头显 SteamVR…",
            _ => "正在按需安装并验证头显，必要时会自动重启头显 SteamVR…",
        },
    );
    let result = connection.manage(op, approved).await?;
    report(tx, &result);
    if result["unchanged"] == true {
        step(tx, "头显版本一致，跳过重复安装。")
    }
    if result["restarted"] == true {
        step(tx, "头显 SteamVR 已重启并通过验证。")
    }
    if !both {
        return Ok(if op == "uninstall" {
            "已卸载头显驱动，保留校准。"
        } else {
            "头显安装完成。"
        });
    }
    match action {
        "disable" => {
            autostart::manifest("disable").map_err(|_| LOCAL)?;
            Ok("双端已禁用，校准与配对已保留。")
        }
        "uninstall" => {
            step(tx, "正在解除本机配对并移除电脑驱动…");
            if pc_dir().map_err(|_| LOCAL)?.join("peer.bin").exists() {
                let script = autostart::setup_script(true).map_err(|_| PAIR)?;
                connection
                    .request("python3 -".into(), script.as_bytes())
                    .await
                    .map_err(|_| PAIR)?;
            }
            remove_local()?;
            credentials::forget(&name).map_err(|_| VAULT)?;
            Ok(if pc_live {
                "双端驱动和本机配对已移除，校准已保留。重启电脑 SteamVR 生效。"
            } else {
                "双端驱动和本机配对已移除，校准已保留。"
            })
        }
        "install" | "enable" => {
            step(tx, "正在安装电脑驱动并配对…");
            pc_live |= pc_config::running().map_err(|_| PC)?;
            pc_setup(false).map_err(|_| DRIVER)?;
            let script = autostart::setup_script(false).map_err(|_| PAIR)?;
            let reply = connection
                .request("python3 -".into(), script.as_bytes())
                .await
                .map_err(|_| PAIR)?;
            step(tx, "正在注册后台自动同步…");
            autostart::accept(ip, &reply).map_err(|_| PAIR)?;
            Ok(installed_message(
                pc_live || pc_config::running().unwrap_or(true),
            ))
        }
        _ => Err(REMOTE),
    }
}
pub const RESTART: &str = "安装完成，请重启电脑端 SteamVR 以加载新驱动。";
pub fn installed_message(live: bool) -> &'static str {
    if live {
        RESTART
    } else {
        "安装完成。下次启动电脑 SteamVR 时会自动加载并同步。"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_notice_only_for_active_session() {
        assert_eq!(installed_message(true), RESTART);
        assert!(!installed_message(false).contains("重启"));
    }
    #[test]
    fn only_whitelisted_log_fields() {
        for s in ["10.0.0.1", "1.0.2\nsecret", "file/name", "1.2.3 credential"] {
            assert_eq!(valid_version(&serde_json::json!({"version":s})), None);
            assert_eq!(problem(s), REMOTE);
        }
    }
    #[test]
    fn version_and_links() {
        assert!(MANAGER.contains(&format!("VERSION = '{}'", env!("CARGO_PKG_VERSION"))));
        assert_eq!(
            GUIDE,
            "https://partner.steamgames.com/doc/steamhardware/steamframe/setup"
        );
        assert_eq!(USER, "steamos");
    }
    #[test]
    fn valid_versions() {
        for s in ["0.5.3", "unknown", "none"] {
            assert_eq!(valid_version(&serde_json::json!({"version":s})), Some(s));
        }
    }
    #[test]
    #[ignore = "Read-only query on an explicitly selected trusted Frame"]
    fn query_frame() {
        let mut pw = Zeroizing::new(String::new());
        std::io::stdin().read_line(&mut pw).unwrap();
        let ip = std::env::var("FRAME_TEST_ADDRESS")
            .unwrap()
            .parse()
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let result = run(
            "query",
            Login {
                ip,
                pw: Zeroizing::new(pw.trim_end_matches(['\r', '\n']).into()),
                save: false,
                use_saved: false,
            },
            &tx,
        );
        for event in rx.try_iter() {
            if let Event::Version(v, _) = event {
                println!("Detected version {v}")
            }
        }
        assert!(result.is_ok(), "{:?}", result.err());
    }
}
