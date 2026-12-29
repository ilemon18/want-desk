#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod update;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager};
use tauri::Manager;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    TrayIcon, TrayIconBuilder,
};
fn system_permissions() -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        Some(stream::permissions())
    }
    #[cfg(windows)]
    {
        None
    }
}
fn tray() -> Result<TrayIcon> {
    let menu = Menu::new();
    for (id, title) in [
        ("open", "打开 WantDesk"),
        ("stop", "停止所有连接"),
        ("exit", "退出"),
    ] {
        menu.append(&MenuItem::with_id(id, title, true, None))?
    }
    let rgba = image::load_from_memory(include_bytes!("../icons/icon.png"))?
        .into_rgba8()
        .into_raw();
    Ok(TrayIconBuilder::new()
        .with_tooltip("WantDesk")
        .with_icon(tray_icon::Icon::from_rgba(rgba, 32, 32)?)
        .with_menu(Box::new(menu))
        .build()?)
}
fn launch() -> Result<auto_launch::AutoLaunch> {
    let path = std::env::current_exe()?;
    let path = path.to_str().ok_or_else(|| anyhow::anyhow!("path"))?;
    let args: &[&str] = &[];
    #[cfg(windows)]
    let auto = auto_launch::AutoLaunch::new("WantDesk", path, args);
    #[cfg(target_os = "macos")]
    let auto = auto_launch::AutoLaunch::new("WantDesk", path, true, args);
    Ok(auto)
}
use std::collections::HashMap;
use tauri::{
    ipc::{Channel, Response},
    State,
};
use tokio::sync::watch;
use wantdesk::{agent::Agent, platform::s, wire::rpc, *};

#[derive(Clone, Copy, Debug, PartialEq)]
enum AgentAccess {
    Off,
    Timed(Instant),
    // Local consent lasts until disconnect, but the peer still limits each turn.
    LocalConnection,
    Connection,
}
impl AgentAccess {
    fn authorize(
        grant: &agent::Grant,
        supported: bool,
        connection: bool,
        now: Instant,
    ) -> Result<Self> {
        ensure!(grant.ai && !grant.temporary, "请在被控端授权 AI");
        if connection {
            if supported {
                return Ok(Self::Connection);
            }
            ensure!(
                grant.write && grant.unattended_write,
                "请升级被控端以授权至断开"
            );
            Ok(Self::LocalConnection)
        } else {
            Ok(Self::Timed(now + Duration::from_secs(900)))
        }
    }
    fn valid(self, now: Instant) -> bool {
        match self {
            Self::Off => false,
            Self::Timed(end) => now < end,
            Self::Connection | Self::LocalConnection => true,
        }
    }
    async fn expired(self) {
        match self {
            Self::Timed(end) => tokio::time::sleep_until(end.into()).await,
            Self::Connection | Self::LocalConnection => std::future::pending().await,
            Self::Off => (),
        }
    }
}
#[test]
fn connection_access_has_no_timer_but_requires_a_grant() {
    let start = Instant::now();
    let grant = agent::Grant {
        ai: true,
        ..Default::default()
    };
    let timed = AgentAccess::authorize(&grant, true, false, start).unwrap();
    assert!(timed.valid(start + Duration::from_secs(899)));
    assert!(!timed.valid(start + Duration::from_secs(900)));
    let session = AgentAccess::authorize(&grant, true, true, start).unwrap();
    assert!(session.valid(start + Duration::from_secs(86400)));
    assert!(!AgentAccess::Off.valid(start));
    assert!(AgentAccess::authorize(&grant, false, true, start).is_err());
    assert!(AgentAccess::authorize(&agent::Grant::default(), true, true, start).is_err());
}
#[test]
fn legacy_full_access_keeps_only_local_consent() {
    let now = Instant::now();
    let grant = agent::Grant {
        ai: true,
        write: true,
        unattended_write: true,
        ..Default::default()
    };
    let access = AgentAccess::authorize(&grant, false, true, now).unwrap();
    assert_eq!(access, AgentAccess::LocalConnection);
    assert!(access.valid(now + Duration::from_secs(3600)));
    let timed = AgentAccess::authorize(&grant, false, false, now).unwrap();
    assert!(!timed.valid(now + Duration::from_secs(900)));
    assert_eq!(
        AgentAccess::authorize(&grant, true, true, now).unwrap(),
        AgentAccess::Connection
    );
    for limited in [
        agent::Grant {
            ai: false,
            ..grant.clone()
        },
        agent::Grant {
            write: false,
            ..grant.clone()
        },
        agent::Grant {
            unattended_write: false,
            ..grant.clone()
        },
        agent::Grant {
            temporary: true,
            ..grant
        },
    ] {
        assert!(AgentAccess::authorize(&limited, false, true, now).is_err());
    }
}
struct Session {
    epoch: u64,
    ip: String,
    c: quinn::Connection,
    grant: agent::Grant,
    access: AgentAccess,
    connection_access: bool,
    clipboard_sync: bool,
    sync: clipboard::SyncState,
    stop: Option<watch::Sender<bool>>,
}
#[derive(Default)]
struct Notifications {
    channel: Option<Channel<()>>,
    retries: Vec<(u64, String)>,
}
struct Desk {
    changes: Mutex<Notifications>,
    a: Agent,
    updates: Mutex<update::Updates>,
    sessions: Mutex<HashMap<String, Session>>,
}
impl Desk {
    fn file_connection(&self, id: &str, host: bool) -> Result<quinn::Connection> {
        Ok(if host {
            self.a
                .st
                .lock()
                .unwrap()
                .file_peer
                .clone()
                .filter(|c| c.stable_id().to_string() == id)
                .context("连接已结束")?
        } else {
            self.connection(id, true)?
        })
    }

    fn connection(&self, id: &str, manual: bool) -> Result<quinn::Connection> {
        let map = self.sessions.lock().unwrap();
        let session = map.get(id).context("已断开")?;
        ensure!(!manual || session.stop.is_none(), "请先停止 Agent");
        Ok(session.c.clone())
    }
    async fn handle(&self, q: V) -> Result<V> {
        let id = s(&q, "id");
        match s(&q, "op") {
            "diagnostic_logs" => diagnostics::logs(q["clear"] == true),
            "models" => assistant::models().await,
            "ui_error" => {
                diagnostics::record("webview", 0, Some("error"), 0);
                Ok(V::Null)
            }
            "status" => {
                let mut st = self.a.st.lock().unwrap();
                if st.role == agent::Role::Receiver {
                    st.refresh_permissions(system_permissions());
                }
                st.prompts.retain(|p| !p.reply.is_closed());
                let prompt = st.prompts.first().map(
                    |p| json!({"title":p.title,"options":p.options,"grant":p.grant,"id":p.id}),
                );
                let sessions = self.sessions.lock().unwrap();
                let retry = std::mem::take(&mut self.changes.lock().unwrap().retries)
                    .into_iter()
                    .filter_map(|(epoch, id)| (epoch == st.epoch).then_some(id))
                    .collect::<Vec<_>>();
                let connected = sessions.values().map(|d| &d.ip).collect::<Vec<_>>();
                let file_peer = st.file_peer.as_ref().map(|c| c.stable_id().to_string());
                let updates = self.updates.lock().unwrap();
                Ok(
                    json!({"role":st.role,"localName":agent::local_name(),"permissions":st.permissions,"requested":st.requested,"aiConnected":st.ai.values().any(|c|c.close_reason().is_none()),"plugins":st.cfg.plugins,"delegation":st.cfg.delegation,"browser":st.cfg.browser,"cua":st.cfg.cua,"tail":st.tail,"tailSharing":st.cfg.tailscale_sharing,"connected":connected,"retry":retry,"epoch":st.epoch,"filePeer":file_peer,"update":updates.status(),"auto":st.cfg.auto_update,"dark":st.cfg.dark,"mcp":st.enabled,"devices":st.cfg.devices,"grants":st.cfg.grants,"found":st.found,"scanning":st.scanning(),"browsing":st.browsing(),"local":st.local_ips,"sharing":st.cfg.sharing,"incoming":st.incoming_peer(),"prompt":prompt,"live":sessions.keys().collect::<Vec<_>>() }),
                )
            }
            "settings" => {
                let exe = std::env::current_exe()?.with_file_name(if cfg!(windows) {
                    "wantdesk-mcp.exe"
                } else {
                    "wantdesk-mcp"
                });
                let login = launch().ok().and_then(|auto| auto.is_enabled().ok());
                let st = self.a.st.lock().unwrap();
                Ok(
                    json!({"browserChannels":assistant::browser::available(),"cuaVersion":assistant::cua::version(),"cuaInstalled":assistant::cua::installed(),"login":login,"log":st.log,"config":{"mcpServers":{"wantdesk":{"command":exe,"args":["serve"]}}}}),
                )
            }
            "login" => {
                let auto = launch()?;
                if q["value"] == true {
                    auto.enable()?
                } else {
                    auto.disable()?
                }
                Ok(V::Null)
            }
            "plugins" | "delegation" | "browser" | "clear_browser" | "cua" | "dark" | "auto"
            | "mcp" | "device_ai" | "forget" | "favorite" | "rename" => {
                let mut st = self.a.st.lock().unwrap();
                let value = q["value"] == true;
                match s(&q, "op") {
                    "browser" | "clear_browser" => {
                        ensure!(
                            st.incoming
                                .values()
                                .all(|(c, _)| c.close_reason().is_some()),
                            "请先断开连接"
                        );
                        if q["op"] == "clear_browser" {
                            assistant::browser::clear_profile()?
                        } else {
                            let cfg: assistant::browser::Settings =
                                serde_json::from_value(q["value"].clone())?;
                            ensure!(
                                !cfg.enabled || cfg.selected().is_some(),
                                "请安装 Chrome 或 Edge 并检查内置驱动"
                            );
                            st.cfg.browser = cfg;
                        }
                    }
                    "plugins" => {
                        ensure!(
                            st.incoming
                                .values()
                                .all(|(c, _)| c.close_reason().is_some()),
                            "请先断开远程连接"
                        );
                        let plugins = serde_json::from_value(q["value"].clone())?;
                        assistant::validate_plugins(&plugins)?;
                        st.cfg.plugins = plugins;
                    }
                    "delegation" => {
                        ensure!(
                            st.incoming
                                .values()
                                .all(|(c, _)| c.close_reason().is_some()),
                            "请先断开远程连接"
                        );
                        st.cfg.delegation = value;
                    }
                    "cua" => {
                        ensure!(
                            !value || assistant::cua::installed(),
                            "内置驱动缺失，请更新应用"
                        );
                        ensure!(
                            st.incoming
                                .values()
                                .all(|(c, _)| c.close_reason().is_some()),
                            "请先断开远程连接再切换 Cua Driver"
                        );
                        st.cfg.cua = value;
                    }
                    "dark" => st.cfg.dark = value,
                    "auto" => st.cfg.auto_update = value,
                    "mcp" => {
                        st.require_controller(st.epoch)?;
                        st.enabled = value;
                        if !value {
                            st.stop()
                        }
                    }
                    op => {
                        let dev = st.cfg.devices.get_mut(id).context("设备已移除")?;
                        match op {
                            "rename" => dev.name = s(&q, "value").trim().to_owned(),
                            "favorite" => dev.favorite = value,
                            "forget" => {
                                st.cfg.devices.remove(id);
                                self.sessions.lock().unwrap().retain(|_, d| {
                                    if d.ip == id {
                                        d.c.close(0u32.into(), b"forget");
                                        false
                                    } else {
                                        true
                                    }
                                });
                            }
                            _ => dev.ai = value,
                        }
                        if op == "forget" || (op == "device_ai" && !value) {
                            if let Some(c) = st.ai.remove(id) {
                                c.close(0u32.into(), b"revoked")
                            }
                        }
                    }
                }
                st.save();
                Ok(V::Null)
            }
            "rescan" => {
                self.a.st.lock().unwrap().request_scan();
                Ok(V::Null)
            }
            "reply" => {
                let mut st = self.a.st.lock().unwrap();
                ensure!(st.prompts.first().is_some_and(|p| p.id == id), "请求已过期");
                let p = st.prompts.remove(0);
                let grant = if q["allow"] != true {
                    None
                } else if p.options {
                    Some(serde_json::from_value(q["grant"].clone())?)
                } else {
                    Some(p.grant)
                };
                let _ = p.reply.send(grant);
                Ok(V::Null)
            }
            #[cfg(target_os = "macos")]
            "permission" => {
                ensure!(self.a.st.lock().unwrap().role == agent::Role::Receiver);
                stream::open_permission(s(&q, "kind"))?;
                Ok(V::Null)
            }
            "diagnose" => {
                let permissions = system_permissions();
                Ok(
                    json!({"permissions":permissions,"displays":platform::displays()?.as_array().map(Vec::len)}),
                )
            }
            "wake" => {
                let mac = s(&q, "mac").replace([':', '-'], "");
                ensure!(
                    mac.len() == 12 && mac.bytes().all(|x| x.is_ascii_hexdigit()),
                    "请输入有效 MAC 地址"
                );
                let mut bytes = vec![255u8; 6];
                for _ in 0..16 {
                    for i in (0..12).step_by(2) {
                        bytes.push(u8::from_str_radix(&mac[i..i + 2], 16)?);
                    }
                }
                let sock = std::net::UdpSocket::bind("0.0.0.0:0")?;
                sock.set_broadcast(true)?;
                sock.send_to(&bytes, "255.255.255.255:9")?;
                Ok(V::Null)
            }
            "file" => {
                let c = self.file_connection(id, q["host"] == true)?;
                let mut packet = json!({"op":"file","action":q["action"],"transfer":q["transfer"],"name":q["name"],"size":q["size"],"targetId":q["targetId"],"token":q["token"],"x":q["x"],"y":q["y"],"source":q["source"]});
                if q["action"] == "chunk" {
                    let bytes = B64.decode(s(&q, "data"))?;
                    ensure!(bytes.len() <= 262144);
                    packet["digest"] =
                        json!(B64.encode(ring::digest::digest(&ring::digest::SHA256, &bytes)));
                    packet["data"] = q["data"].clone();
                }
                Ok(rpc(&c, packet).await?.0)
            }
            "grant" | "revoke" => {
                let mut st = self.a.st.lock().unwrap();
                ensure!(st.cfg.grants.contains_key(id), "已撤销");
                if q["op"] == "grant" {
                    let mut g: agent::Grant = serde_json::from_value(q["grant"].clone())?;
                    g.write &= g.ai;
                    g.browser &= g.ai;
                    g.unattended_write &= g.write;
                    g.commands &= g.write;
                    g.temporary = false;
                    st.cfg.grants.insert(id.into(), g);
                } else {
                    st.cfg.grants.remove(id);
                }

                if let Some((c, _)) = st.incoming.remove(id) {
                    st.file_peer = None;
                    c.close(0u32.into(), b"revoked");
                }
                st.note("已更新设备授权".into());
                st.save();
                Ok(V::Null)
            }
            "tail_refresh" => {
                self.a.st.lock().unwrap().tail_refresh.notify_one();
                Ok(V::Null)
            }
            "tail_download" => {
                #[cfg(target_os = "macos")]
                let mut cmd = tokio::process::Command::new("/usr/bin/open");
                #[cfg(windows)]
                let mut cmd = tokio::process::Command::new("explorer.exe");
                cmd.arg("https://tailscale.com/download").spawn()?;
                Ok(V::Null)
            }
            "tail_share" => {
                let mut st = self.a.st.lock().unwrap();
                st.share_tail(q["value"] == true)?;
                st.save();
                Ok(V::Null)
            }
            "role" | "emergency" | "share" | "disconnect_guest" => {
                let mut st = self.a.st.lock().unwrap();
                if q["op"] == "role" {
                    let role: agent::Role = serde_json::from_value(q["value"].clone())?;
                    ensure!(
                        q["epoch"] == st.epoch
                            && (role == agent::Role::Unselected
                                || st.role == agent::Role::Unselected),
                        "模式已变化"
                    );
                    if role == agent::Role::Receiver {
                        st.refresh_permissions(system_permissions());
                    }
                    st.change_role(role);
                } else if q["op"] == "disconnect_guest" {
                    ensure!(st.role == agent::Role::Receiver);
                    st.stop();
                } else {
                    ensure!(q["op"] == "emergency" || st.role == agent::Role::Receiver);
                    st.requested = q["op"] == "share" && q["value"] == true;
                    if !st.requested {
                        st.share_tail(false)?;
                        st.stop();
                    }
                    let permissions = st.permissions;
                    st.refresh_permissions(permissions);
                }
                for (_, session) in self.sessions.lock().unwrap().drain() {
                    if let Some(stop) = session.stop {
                        let _ = stop.send(true);
                    }
                    session.c.close(0u32.into(), b"stop");
                }
                st.save();
                Ok(V::Null)
            }
            "connect" => {
                let epoch = q["generation"].as_u64().context("缺少连接状态")?;
                self.a.st.lock().unwrap().require_controller(epoch)?;
                let resolved = self
                    .a
                    .st
                    .lock()
                    .unwrap()
                    .tail
                    .resolve(s(&q, "ip"))?
                    .to_string();
                let ip = resolved.as_str();
                if let Some(expected) = q["epoch"].as_u64() {
                    ensure!(
                        expected == epoch
                            && self
                                .a
                                .st
                                .lock()
                                .unwrap()
                                .cfg
                                .devices
                                .get(ip)
                                .is_some_and(|d| d.pin == q["pin"]),
                        "重连已取消"
                    );
                }
                if q["epoch"].is_number() {
                    ensure!(
                        !self.a.st.lock().unwrap().ai.contains_key(ip),
                        "MCP 正在使用该设备"
                    )
                } else if let Some(c) = self.a.st.lock().unwrap().ai.remove(ip) {
                    c.close(0u32.into(), b"manual")
                }
                let (c, info) = self.a.connect(ip, false, epoch).await?;
                if info["workbench"] != 1 {
                    c.close(0u32.into(), b"upgrade");
                    bail!("请将被控端升级到新版 WantDesk")
                }
                let (displays, _) = rpc(&c, json!({"op":"list_displays"})).await?;
                let key = B64.encode(random()?);
                let st = self.a.st.lock().unwrap();
                ensure!(epoch == st.epoch, "已停止");
                let pin = &st.cfg.devices.get(ip).context("设备已移除")?.pin;
                if info["grant"]["files"] == true {
                    let a = self.a.clone();
                    let peer = c.clone();
                    tokio::spawn(async move {
                        let _ = transfer::reverse(a, peer).await;
                    });
                }
                let mut map = self.sessions.lock().unwrap();
                map.retain(|_, session| {
                    if session.ip == ip || !st.cfg.devices.contains_key(&session.ip) {
                        session.c.close(0u32.into(), b"replaced");
                        false
                    } else {
                        true
                    }
                });
                map.insert(
                    key.clone(),
                    Session {
                        epoch,
                        ip: ip.into(),
                        c: c.clone(),
                        grant: serde_json::from_value(info["grant"].clone())?,
                        access: AgentAccess::Off,
                        connection_access: info["connection_access"] == true,
                        clipboard_sync: info["clipboard_sync"] == true,
                        sync: Default::default(),
                        stop: None,
                    },
                );
                tokio::spawn(async move {
                    loop {
                        tokio::select! {_=c.closed()=>break,_=tokio::time::sleep(Duration::from_secs(35))=>{}}
                        if rpc(&c, json!({"op":"ping"})).await.is_err() {
                            c.close(0u32.into(), b"timeout");
                            break;
                        }
                    }
                });
                Ok(json!({"id":key,"ip":ip,"pin":pin,"info":info,"displays":displays}))
            }
            "disconnect" => {
                if let Some(d) = self.sessions.lock().unwrap().remove(id) {
                    d.c.close(0u32.into(), b"end")
                }
                Ok(V::Null)
            }
            "authorize" | "stop" | "deauthorize" => {
                let mut map = self.sessions.lock().unwrap();
                let d = map.get_mut(id).context("已断开")?;
                if q["op"] == "authorize" {
                    ensure!(d.stop.is_none(), "请先停止当前任务");
                    d.access = AgentAccess::authorize(
                        &d.grant,
                        d.connection_access,
                        q["connection"] == true,
                        Instant::now(),
                    )?;
                } else {
                    if q["op"] == "deauthorize" {
                        d.access = AgentAccess::Off;
                    }
                    if let Some(stop) = d.stop.as_mut() {
                        let _ = stop.send(true);
                    }
                }
                Ok(V::Null)
            }
            "codex" => {
                let output = tokio::process::Command::new(assistant::executable())
                    .arg("--version")
                    .output()
                    .await
                    .context("未找到 Codex CLI")?;
                Ok(json!(String::from_utf8_lossy(&output.stdout).trim()))
            }
            "clipboard_sync" => {
                let key = s(&q, "key");
                let (c, request, current) = {
                    let mut sessions = self.sessions.lock().unwrap();
                    let d = sessions.get_mut(id).context("已断开")?;
                    if q["stop"] == true {
                        if d.sync.matches(key) {
                            d.sync = Default::default();
                        }
                        return Ok(V::Null);
                    }
                    ensure!(
                        d.stop.is_none() && d.clipboard_sync && d.grant.can_sync(false),
                        "无同步权限"
                    );
                    if q["start"] == true {
                        d.sync = clipboard::SyncState::start(key)?;
                    }
                    let (request, current) = d.sync.request(key)?;
                    (d.c.clone(), request, current)
                };
                let (reply, _) = tokio::time::timeout(Duration::from_secs(2), rpc(&c, request))
                    .await
                    .context("同步超时")??;
                let mut sessions = self.sessions.lock().unwrap();
                let d = sessions.get_mut(id).context("已断开")?;
                ensure!(d.stop.is_none() && c.close_reason().is_none(), "同步已停止");
                Ok(json!(d.sync.finish(key, current, &reply)?))
            }
            "clipboard" => {
                let c = self.connection(id, true)?;
                let mut cmd = json!({"op":"clipboard"});
                if q["send"] == true {
                    let text = arboard::Clipboard::new()?.get_text()?;
                    ensure!(text.len() < 65536, "剪贴板内容过长");
                    cmd["text"] = json!(text);
                }
                let (result, _) = rpc(&c, cmd).await?;
                if q["send"] != true {
                    let text = result["text"].as_str().context("未收到文本")?;
                    ensure!(text.len() < 65536);
                    arboard::Clipboard::new()?.set_text(text.to_owned())?;
                }
                Ok(V::Null)
            }
            "input" => {
                let cmd = q["cmd"].clone();
                let op = s(&cmd, "op");
                ensure!(
                    cmd.get("assistant").is_none()
                        && matches!(
                            op,
                            "pause_video"
                                | "select_display"
                                | "click"
                                | "double_click"
                                | "drag"
                                | "scroll"
                                | "hotkey"
                                | "press_key"
                                | "type_text"
                                | "mouse_move"
                                | "down"
                                | "up"
                                | "release"
                        )
                );
                let c = self.connection(
                    id,
                    !matches!(op, "pause_video" | "select_display" | "release"),
                )?;
                Ok(rpc(&c, cmd).await?.0)
            }
            _ => bail!("未知命令"),
        }
    }
}
#[tauri::command]
fn subscribe(d: State<'_, Desk>, events: Channel<()>) {
    d.changes.lock().unwrap().channel = Some(events);
}
#[tauri::command]
async fn native_drag(
    window: tauri::Window,
    d: State<'_, Desk>,
    q: V,
    progress: Channel<V>,
) -> Result<V, String> {
    let c = d.connection(s(&q, "id"), true).map_err(|e| e.to_string())?;
    drag::start(window, c, q, progress)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn command(window: tauri::Window, d: State<'_, Desk>, q: V) -> Result<V, String> {
    if q["op"] == "update" {
        let mut st = d.a.st.lock().unwrap();
        let active = st.prompts.iter().any(|p| !p.reply.is_closed())
            || st
                .incoming
                .values()
                .any(|(c, _)| c.close_reason().is_none())
            || st.ai.values().any(|c| c.close_reason().is_none())
            || d.sessions
                .lock()
                .unwrap()
                .values()
                .any(|session| session.c.close_reason().is_none());
        if d.updates
            .lock()
            .unwrap()
            .apply(s(&q, "action"), active)
            .map_err(|e| e.to_string())?
        {
            st.stop();
            drop(st);
            window.app_handle().exit(0);
        }
        return Ok(V::Null);
    }
    if q["op"] == "fullscreen" {
        window
            .set_fullscreen(q["value"] == true)
            .map_err(|e| e.to_string())?;
        return Ok(V::Null);
    }
    let stage = match s(&q, "op") {
        "connect" => "connect",
        "file" => "transfer.send",
        "input" => "desktop.input",
        "codex" => "codex.version",
        "models" => "codex.models",
        "clipboard" => "clipboard",
        "authorize" if q["connection"] == true => "agent.authorize.connection",
        "authorize" => "agent.authorize",
        "deauthorize" => "agent.revoke",
        "wake" => "wake",
        "diagnose" => "diagnose",
        "share" => "share",
        "grant" | "revoke" => "permissions",
        "status" => "status",
        _ => "desktop.command",
    };
    let start = Instant::now();
    let result = d.handle(q).await;
    if result.is_err()
        || matches!(
            stage,
            "connect"
                | "agent.authorize.connection"
                | "agent.revoke"
                | "agent.authorize"
                | "permissions"
                | "share"
        )
    {
        diagnostics::record(
            stage,
            0,
            result.as_ref().err().map(|e| e.to_string()).as_deref(),
            start.elapsed().as_millis(),
        );
    }
    result.map_err(|e| e.to_string())
}
#[tauri::command]
async fn file_chunk(d: State<'_, Desk>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let result: Result<()> = async {
        let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
            bail!("文件数据无效")
        };
        let field = |k: &str| {
            request
                .headers()
                .get(k)
                .and_then(|v| v.to_str().ok())
                .context("文件参数无效")
        };
        let c = d.file_connection(field("x-id")?, field("x-host")? == "1")?;
        let binary = field("x-binary")? == "1";
        ensure!(
            !bytes.is_empty()
                && bytes.len()
                    <= if binary {
                        transfer::WINDOW
                    } else {
                        transfer::BLOCK
                    }
        );
        let mut q = json!({"op":"file","transfer":field("x-transfer")?});
        let hashes = transfer::digests(bytes);
        if binary {
            q["action"] = json!("batch");
            q["digests"] = json!(hashes);
            wire::rpc_bytes(&c, q, bytes).await?;
        } else {
            q["action"] = json!("chunk");
            q["digest"] = json!(hashes[0]);
            q["data"] = json!(B64.encode(bytes));
            rpc(&c, q).await?;
        }
        Ok(())
    }
    .await;
    result.map_err(|e| diagnostics::failure("transfer.send", e))
}
#[tauri::command]
async fn frame(d: State<'_, Desk>, id: String, settings: V) -> Result<Response, String> {
    let c = d
        .connection(&id, false)
        .map_err(|e| diagnostics::failure("frame.session", e))?;
    let (mut meta,data)=rpc(&c,json!({"op":"frame","avc":settings["avc"],"size":settings["size"],"fps":settings["fps"],"quality":settings["quality"],"cached":settings["cached"]})).await.map_err(|e|diagnostics::failure("frame.rpc",e))?;
    meta["rtt"] = json!(c.rtt().as_millis());
    let mut bytes = meta.to_string().into_bytes();
    bytes.push(b'\n');
    bytes.extend(data);
    Ok(Response::new(bytes))
}
#[tauri::command]
async fn turn(
    d: State<'_, Desk>,
    id: String,
    text: String,
    model: String,
    mode: String,
    effort: String,
    image: Option<String>,
    events: Channel<V>,
) -> Result<(), String> {
    let (stop, mut cancel) = watch::channel(false);
    let key = B64.encode(random().map_err(|e| e.to_string())?);
    let (c, access, require_ack) = {
        let mut map = d.sessions.lock().unwrap();
        let session = map
            .get_mut(&id)
            .ok_or_else(|| diagnostics::failure("agent.session", "已断开"))?;
        if !session.access.valid(Instant::now()) {
            return Err(diagnostics::failure("agent.permission", "请重新授权"));
        }
        if session.stop.is_some() {
            return Err(diagnostics::failure("agent.busy", "任务执行中"));
        }
        match mode.as_str() {
            "read" => {}
            "confirm" if session.grant.write => {}
            "auto" if session.grant.write && session.grant.unattended_write => {}
            _ => {
                return Err(diagnostics::failure(
                    "agent.permission",
                    "所选权限超出被控端授权",
                ))
            }
        }
        session.stop = Some(stop);
        (
            session.c.clone(),
            session.access,
            mode == "confirm" && session.grant.unattended_write,
        )
    };
    let trace = diagnostics::trace();
    let started = Instant::now();
    diagnostics::record("agent.begin", trace, None, 0);
    let _ = events.send(json!({"trace":trace}));
    let run = async {
        let (ack, _) = rpc(&c, json!({"op":"begin","assistant":key,"mode":mode,"connection_access":access==AgentAccess::Connection}))
            .await
            .inspect_err(|e| diagnostics::record("agent.remote", trace, Some(&e.to_string()), 0))?;
        ensure!(
            access != AgentAccess::Connection || ack["connection_access"] == true,
            "被控端未确认长期授权，请重新授权"
        );
        ensure!(
            !require_ack || ack["confirm"] == true,
            "请升级被控端以使用逐次确认"
        );
        assistant::run(
            &c,
            &key,
            &text,
            &model,
            mode == "read",
            &ack,
            &effort,
            image,
            trace,
            None,
            |v| {
                let _ = events.send(v);
            },
        )
        .await
    };
    let result = tokio::select! {
        biased;
        _=access.expired()=>Err("请重新授权".into()),
        _=cancel.changed()=>Err("已停止".into()),
        _=c.closed()=>Err("连接已关闭".into()),
        r=run=>r.map_err(|e|e.to_string())
    };
    if !matches!(
        tokio::time::timeout(
            Duration::from_secs(3),
            rpc(&c, json!({"op":"stop","assistant":key}))
        )
        .await,
        Ok(Ok(_))
    ) {
        diagnostics::record("agent.stop", trace, Some("stop failed"), 0);
        c.close(0u32.into(), b"stop failed")
    }
    if let Some(session) = d.sessions.lock().unwrap().get_mut(&id) {
        session.stop = None
    }
    diagnostics::record(
        "agent.end",
        trace,
        result.as_ref().err().map(String::as_str),
        started.elapsed().as_millis(),
    );
    result
}
fn main() {
    diagnostics::record("app.start", 0, None, 0);
    let a = tauri::async_runtime::block_on(async { Agent::start() })
        .expect("请退出其他 WantDesk 实例后重试");
    let app = tauri::Builder::default()
        .manage(Desk {
            a,
            updates: Default::default(),
            changes: Mutex::default(),
            sessions: Mutex::default(),
        })
        .invoke_handler(tauri::generate_handler![
            command,
            frame,
            turn,
            file_chunk,
            subscribe,
            native_drag
        ])
        .build(tauri::generate_context!())
        .expect("WantDesk");
    let tray = tray().ok();
    let hot = GlobalHotKeyManager::new()
        .ok()
        .filter(|m| m.register("Control+Shift+F12".parse().unwrap()).is_ok());
    let mut alert = false;
    app.run(move |app, event| {
        let _ = &hot;
        if matches!(event, tauri::RunEvent::MainEventsCleared) {
            if let Some(icon) = &tray {
                let desk = app.state::<Desk>();
                let st = desk.a.st.lock().unwrap();
                let active = !st.incoming.is_empty()
                    || !st.ai.is_empty()
                    || desk
                        .sessions
                        .lock()
                        .unwrap()
                        .values()
                        .any(|d| d.stop.is_some());
                drop(st);
                if active != alert {
                    alert = active;
                    icon.set_title(active.then_some("● WantDesk"));
                    let _ = icon.set_tooltip(Some(if active {
                        "WantDesk · 远程连接中"
                    } else {
                        "WantDesk"
                    }));
                }
            }
        }
        if !matches!(event, tauri::RunEvent::Ready) {
            return;
        }
        let window = app.get_webview_window("main").unwrap();
        if tray.is_some() {
            let w = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if w.hide().is_ok() {
                        api.prevent_close()
                    }
                }
            });
        }
        let handle = app.clone();
        std::thread::spawn(move || {
            let desk = handle.state::<Desk>();
            let mut last_prompt = None;
            let mut last_state = None;
            loop {
                let mut show = false;
                let mut stop = GlobalHotKeyEvent::receiver().try_recv().is_ok();
                while let Ok(e) = MenuEvent::receiver().try_recv() {
                    match e.id.0.as_str() {
                        "exit" => {
                            handle.exit(0);
                            return;
                        }
                        "stop" => stop = true,
                        _ => show = true,
                    }
                }
                if stop {
                    let _ = tauri::async_runtime::block_on(desk.handle(json!({"op":"emergency"})));
                }
                let (prompt, auto_update, changed) = {
                    let mut st = desk.a.st.lock().unwrap();
                    st.prompts.retain(|p| !p.reply.is_closed());
                    let mut sessions = desk.sessions.lock().unwrap();
                    let mut retry = vec![];
                    sessions.retain(|key, session| {
                        if matches!(
                            session.c.close_reason(),
                            Some(quinn::ConnectionError::TimedOut)
                        ) && session.epoch == st.epoch
                            && session.grant.auto
                            && !session.grant.temporary
                        {
                            retry.push((session.epoch, key.clone()));
                            false
                        } else {
                            session.c.close_reason().is_none()
                        }
                    });

                    let prompt = st.prompts.first().map(|p| p.id.clone());
                    let state = (
                        st.epoch,
                        st.incoming.values().next().map(|(c, _)| c.stable_id()),
                        st.revision,
                        st.scanning(),
                        st.browsing(),
                        st.local_ips.clone(),
                        st.enabled,
                        st.file_peer.as_ref().map(|c| c.stable_id()),
                        sessions.keys().cloned().collect::<Vec<_>>(),
                        desk.updates.lock().unwrap().status(),
                    );
                    let changed = last_state.as_ref() != Some(&state)
                        || !retry.is_empty()
                        || prompt != last_prompt;
                    if changed {
                        last_state = Some(state)
                    }
                    if !retry.is_empty() {
                        desk.changes.lock().unwrap().retries.extend(retry)
                    }
                    (prompt, st.cfg.auto_update, changed)
                };
                if changed || stop {
                    let channel = desk.changes.lock().unwrap().channel.clone();
                    if let Some(channel) = channel {
                        let _ = channel.send(());
                    }
                }
                // Keep checking even when the hidden WebView throttles its timers.
                desk.updates.lock().unwrap().tick(auto_update);
                if show || stop || (prompt.is_some() && prompt != last_prompt) {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
                last_prompt = prompt;
                std::thread::sleep(Duration::from_millis(150));
            }
        });
    });
}
