mod video;
use crate::assistant::{browser, cua, desktop, local};
use crate::{platform::*, wire::*, *};
use quinn::{Connection, Endpoint};
type Request = (quinn::SendStream, V, Instant);
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::{IpAddr, Ipv4Addr, SocketAddr},
};
use tokio::{sync::oneshot, time::timeout};
#[derive(Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Grant {
    pub control: bool,
    pub auto: bool,
    pub clip: bool,
    pub clip_sync: bool,
    pub files: bool,
    pub temporary: bool,
    pub ai: bool,
    pub write: bool,
    pub unattended_write: bool,
    pub commands: bool,
    pub browser: bool,
}
impl Grant {
    pub fn can_sync(&self, ai: bool) -> bool {
        !ai && !self.temporary && self.control && self.clip && self.clip_sync
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    pub name: String,
    pub pin: String,
    pub favorite: bool,
    pub recent: u64,
    pub ai: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub devices: BTreeMap<String, Device>,
    pub grants: BTreeMap<String, Grant>,
    #[serde(skip)]
    pub sharing: bool,
    #[serde(skip)]
    pub tailscale_sharing: bool,
    pub dark: bool,
    pub auto_update: bool,
    pub plugins: local::Plugins,
    pub delegation: bool,
    pub cua: bool,
    pub browser: browser::Settings,
}
pub struct Prompt {
    pub id: String,
    pub title: String,
    pub grant: Grant,
    pub options: bool,
    tail: bool,
    pub reply: oneshot::Sender<Option<Grant>>,
}
pub struct IncomingAccess {
    ai: bool,
    control: bool,
}
#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    Unselected,
    Controller,
    Receiver,
}

pub fn local_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "WantDesk".into())
}

#[derive(Default)]
pub struct State {
    pub role: Role,
    pub permissions: Option<i32>,
    pub requested: bool,
    pub cfg: Config,
    pub prompts: Vec<Prompt>,
    pub file_peer: Option<Connection>,
    pub incoming: BTreeMap<String, (Connection, IncomingAccess)>,
    pub tail: tailscale::Network,
    pub tail_refresh: Arc<tokio::sync::Notify>,
    tail_epoch: u64,
    pub local_ips: Vec<Ipv4Addr>,
    rescan: bool,
    scan_started: Option<Instant>,
    pub revision: u64,
    pub found: BTreeMap<String, String>,
    pub log: Vec<String>,
    pub ai: BTreeMap<String, Connection>,
    pub enabled: bool,
    pub epoch: u64,
}
impl State {
    pub fn require_controller(&self, epoch: u64) -> Result<()> {
        ensure!(
            self.role == Role::Controller && self.epoch == epoch,
            "请先选择「控制其他电脑」"
        );
        Ok(())
    }
    pub fn refresh_permissions(&mut self, permissions: Option<i32>) {
        if self.permissions != permissions
            && self.cfg.sharing
            && permissions.is_some_and(|p| p & 3 != 3)
        {
            self.stop();
            if permissions.is_some_and(|p| p & 1 == 0) {
                let _ = self.share_tail(false);
            }
        }
        self.permissions = permissions;
        self.cfg.sharing =
            self.role == Role::Receiver && self.requested && permissions.is_none_or(|p| p & 1 != 0);
    }
    pub fn change_role(&mut self, role: Role) {
        self.stop();
        let _ = self.share_tail(false);
        self.role = role;
        self.requested = role == Role::Receiver;
        self.refresh_permissions(self.permissions);
        self.request_scan();
    }

    pub fn incoming_peer(&self) -> Option<V> {
        let (id, (connection, access)) = self.incoming.first_key_value()?;
        if connection.close_reason().is_some() {
            return None;
        }
        let name = self
            .cfg
            .devices
            .values()
            .find(|device| &device.pin == id)
            .map(|device| device.name.trim())
            .filter(|name| !name.is_empty() && name.parse::<IpAddr>().is_err());
        Some(json!({
            "ip": connection.remote_address().ip(),
            "name": name,
            "ai": access.ai,
            "control": access.control,
        }))
    }

    fn admission(&self, remote: SocketAddr, local: Option<IpAddr>) -> Option<(u64, Option<u64>)> {
        if self.role != Role::Receiver || !self.cfg.sharing {
            return None;
        }
        if lan(remote) && !matches!(local,Some(IpAddr::V4(ip)) if shared_range(ip)) {
            return Some((self.epoch, None));
        }
        let IpAddr::V4(ip) = remote.ip() else {
            return None;
        };
        (self.cfg.tailscale_sharing
            && self.tail.status == tailscale::Status::Running
            && self.tail.peers.contains_key(&ip)
            && local.is_some()
            && self.tail.ip.map(IpAddr::V4) == local)
            .then_some((self.epoch, Some(self.tail_epoch)))
    }
    pub fn share_tail(&mut self, on: bool) -> Result<()> {
        ensure!(
            !on || (self.cfg.sharing && self.tail.status == tailscale::Status::Running),
            "请先连接 Tailscale 并开启共享本机"
        );
        self.cfg.tailscale_sharing = on;
        if on {
            self.tail_refresh.notify_one();
        } else {
            self.tail_epoch += 1;
            self.prompts.retain(|p| !p.tail);
            self.incoming.retain(|_, (c, _)| {
                if lan(c.remote_address()) {
                    return true;
                }
                c.close(0u32.into(), b"private sharing disabled");
                false
            });
            if self
                .file_peer
                .as_ref()
                .is_some_and(|c| !lan(c.remote_address()))
            {
                self.file_peer = None
            }
        }
        Ok(())
    }
    pub fn request_scan(&mut self) {
        self.rescan = true;
    }
    pub fn scanning(&self) -> bool {
        self.rescan
            || self
                .scan_started
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
    }
    pub fn browsing(&self) -> bool {
        self.scan_started.is_some()
    }
    fn begin_scan(&mut self) {
        self.rescan = false;
        self.scan_started = (self.role == Role::Controller).then(Instant::now);
        self.update_found(Default::default());
    }
    fn update_found(&mut self, found: BTreeMap<String, String>) {
        if self.found != found {
            self.found = found;
            self.revision += 1;
        }
    }
    pub fn save(&mut self) {
        self.revision += 1;
        if cfg!(test) {
            return;
        }
        let r = (|| -> Result<()> {
            let p = path()?;
            let tmp = p.with_extension("new");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&self.cfg)?)?;
            std::fs::rename(tmp, p)?;
            Ok(())
        })();
        if let Err(e) = r {
            diagnostics::failure("settings.save", &e);
            self.note(e.to_string())
        }
    }
    pub fn note(&mut self, t: String) {
        self.log.insert(0, format!("{}  {}", now(), t));
        self.log.truncate(200)
    }
    pub fn stop(&mut self) {
        self.file_peer = None;
        self.enabled = false;
        self.epoch += 1;
        for (_, c) in std::mem::take(&mut self.ai) {
            c.close(0u32.into(), b"stop")
        }
        for (_, (c, _)) in std::mem::take(&mut self.incoming) {
            c.close(0u32.into(), b"stop")
        }
        self.prompts.clear()
    }
}
fn path() -> Result<std::path::PathBuf> {
    let dir = dirs::data_local_dir().context("data")?.join("NetPilot");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("devices.json"))
}
#[derive(Clone)]
pub struct Agent {
    pub st: Arc<Mutex<State>>,
    pub ep: Endpoint,
    pub key: Arc<Identity>,
}
pub fn device_ip(ip: &Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

#[derive(Default)]
struct Services(BTreeMap<String, (String, Vec<Ipv4Addr>)>);
impl Services {
    fn visible(&self, local: &[Ipv4Addr]) -> BTreeMap<String, String> {
        self.0
            .values()
            .flat_map(|(name, ips)| {
                ips.iter()
                    .filter(|ip| device_ip(ip) && !local.contains(ip))
                    .map(|ip| (ip.to_string(), name.clone()))
            })
            .collect()
    }
}

impl Agent {
    pub fn start() -> Result<Self> {
        let ep = endpoint(([0, 0, 0, 0], PORT).into())?;
        let key = Arc::new(Identity::new(&secret("identity-v1", true)?)?);
        let mut st = State::default();
        if path()?.exists() {
            st.cfg = serde_json::from_slice(&std::fs::read(path()?)?)?
        }
        let a = Self {
            ep,
            key,
            st: Arc::new(Mutex::new(st)),
        };
        tokio::spawn(tailscale::monitor(a.st.clone()));
        let b = a.clone();
        tokio::spawn(async move {
            while let Some(req) = b.ep.accept().await {
                let Some(admission) =
                    b.st.lock()
                        .unwrap()
                        .admission(req.remote_address(), req.local_ip())
                else {
                    req.refuse();
                    continue;
                };
                let a = b.clone();
                tokio::spawn(async move {
                    if let Ok(c) = req.await {
                        if let Err(e) = a.host(c, admission).await {
                            diagnostics::failure("host.session", e);
                        }
                    }
                });
            }
        });
        let b = a.clone();
        std::thread::spawn(move || loop {
            b.st.lock().unwrap().begin_scan();
            if let Err(e) = b.discover() {
                diagnostics::failure("discovery", &e);
                let mut st = b.st.lock().unwrap();
                st.note(format!("自动发现失败，稍后重试 · {e}"));
                st.scan_started = None;
                st.update_found(Default::default());
                drop(st);
                for _ in 0..10 {
                    if b.st.lock().unwrap().rescan {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
        let b = a.clone();
        tokio::spawn(async move {
            if let Err(e) = mcp::serve(b.clone()).await {
                diagnostics::failure("mcp.serve", &e);
                b.st.lock().unwrap().note(e.to_string())
            }
        });
        Ok(a)
    }
    fn refresh_ips(&self) {
        let mut local = if_addrs::get_if_addrs()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|iface| match iface.ip() {
                IpAddr::V4(ip) if device_ip(&ip) => Some(ip),
                _ => None,
            })
            .collect::<Vec<_>>();
        local.sort_by_key(|ip| (ip.is_link_local(), *ip));
        local.dedup();
        self.st.lock().unwrap().local_ips = local;
    }
    fn discover(&self) -> Result<()> {
        use mdns_sd::*;
        self.refresh_ips();
        let d = ServiceDaemon::new()?;
        let result = self.browse(&d);
        let _ = d.shutdown();
        result
    }
    fn browse(&self, d: &mdns_sd::ServiceDaemon) -> Result<()> {
        use mdns_sd::*;
        let kind = "_netpilot._udp.local.";
        let id = self
            .key
            .id()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(12)
            .collect::<String>();
        let name = local_name();
        let scanning = self.st.lock().unwrap().role == Role::Controller;
        let rx = scanning.then(|| d.browse(kind)).transpose()?;
        let mut published = false;
        let mut services = Services::default();
        let mut refreshed = Instant::now();
        loop {
            if refreshed.elapsed() >= Duration::from_secs(5) {
                self.refresh_ips();
                let mut st = self.st.lock().unwrap();
                let found = services.visible(&st.local_ips);
                st.update_found(found);
                refreshed = Instant::now();
            }
            let share = {
                let st = self.st.lock().unwrap();
                // A fresh daemon issues new mDNS queries without replaying cached peers.
                if st.rescan {
                    return Ok(());
                }
                st.cfg.sharing
            };
            if share != published {
                let service = ServiceInfo::new(
                    kind,
                    &id,
                    &format!("np-{id}.local."),
                    "",
                    PORT,
                    &[("name", name.as_str())][..],
                )?
                .enable_addr_auto();
                if share {
                    d.register(service)?
                } else {
                    d.unregister(service.get_fullname())?;
                }
                published = share;
            }
            let Some(rx) = &rx else {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            };
            match rx.recv_timeout(Duration::from_secs(1)) {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    let key = info.get_fullname();
                    if key.eq_ignore_ascii_case(&format!("{id}.{kind}")) {
                        continue;
                    }
                    if info.get_port() == PORT {
                        let label = info.get_property_val_str("name").unwrap_or("WantDesk");
                        services.0.insert(
                            key.to_owned(),
                            (
                                label.to_owned(),
                                info.get_addresses_v4().into_iter().collect(),
                            ),
                        );
                    } else {
                        services.0.remove(key);
                    }
                }
                Ok(ServiceEvent::ServiceRemoved(_, name)) => {
                    services.0.remove(&name);
                }
                Err(_) if rx.is_disconnected() => bail!("mDNS 已断开"),
                _ => continue,
            }
            let mut st = self.st.lock().unwrap();
            let found = services.visible(&st.local_ips);
            st.update_found(found);
        }
    }
    pub(crate) async fn ask(&self, title: String, grant: Grant, options: bool) -> Result<Grant> {
        self.ask_for(title, grant, options, None, None).await
    }
    async fn ask_for(
        &self,
        title: String,
        grant: Grant,
        options: bool,
        tail: Option<u64>,
        epoch: Option<u64>,
    ) -> Result<Grant> {
        let (reply, rx) = oneshot::channel();
        {
            let mut st = self.st.lock().unwrap();
            ensure!(epoch.is_none_or(|e| e == st.epoch), "已停止");
            ensure!(tail.is_none() || tail == Some(st.tail_epoch), "共享已关闭");
            ensure!(st.prompts.len() < 5);
            st.prompts.push(Prompt {
                id: B64.encode(random()?),
                title,
                grant,
                options,
                tail: tail.is_some(),
                reply,
            });
        }
        timeout(Duration::from_secs(55), rx)
            .await??
            .context("已拒绝")
    }
    pub async fn connect(&self, ip: &str, ai: bool, epoch: u64) -> Result<(Connection, V)> {
        self.st.lock().unwrap().require_controller(epoch)?;
        let addr: SocketAddr = format!("{ip}:{PORT}").parse()?;
        if !lan(addr) {
            self.st.lock().unwrap().tail.resolve(ip)?;
        }
        let d = self
            .st
            .lock()
            .unwrap()
            .cfg
            .devices
            .get(ip)
            .cloned()
            .unwrap_or_default();
        ensure!(!ai || (!d.pin.is_empty() && d.ai), "未授权 AI");
        let transport = timeout(Duration::from_secs(6), self.ep.connect(addr, "localhost")?)
            .await
            .inspect_err(|e| {
                diagnostics::failure("connect.transport", e);
            })
            .map_err(anyhow::Error::from)
            .and_then(|r| r.map_err(anyhow::Error::from));
        let c = transport.map_err(|e| {
            if lan(addr) {
                e
            } else {
                anyhow::anyhow!("请检查对端共享设置、防火墙及 Tailscale 访问规则（{e}）")
            }
        })?;
        let (id, code) = timeout(Duration::from_secs(5), self.key.auth(&c, true))
            .await
            .inspect_err(|e| {
                diagnostics::failure("connect.identity", e);
            })?
            .inspect_err(|e| {
                diagnostics::failure("connect.identity", e);
            })?;
        ensure!(id != self.key.id(), "不能连接本机");
        ensure!(
            d.pin.is_empty() || d.pin == id,
            "设备身份已变化，请重新核对"
        );
        let previous = if d.pin.is_empty() && !ai {
            self.st
                .lock()
                .unwrap()
                .cfg
                .devices
                .iter()
                .find(|(_, dev)| dev.pin == id)
                .map(|(k, _)| k.clone())
        } else {
            None
        };
        self.st.lock().unwrap().require_controller(epoch)?;
        let open = rpc(
            &c,
            json!({"op":"open","ai":ai,"pair":d.pin.is_empty(),"files":!ai}),
        );
        let confirm = async {
            if d.pin.is_empty() {
                self.ask_for(
                    format!(
                        "{}连接 {ip} · 请核对两端校验码 {code}",
                        previous
                            .as_ref()
                            .map(|old| format!("已验证设备 {old} 地址变化，允许迁移？\n"))
                            .unwrap_or_default()
                    ),
                    Grant::default(),
                    false,
                    None,
                    Some(epoch),
                )
                .await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let ((v, _), _) = tokio::try_join!(open, confirm).inspect_err(|e| {
            diagnostics::failure("connect.approval", e);
        })?;
        let mut st = self.st.lock().unwrap();
        st.require_controller(epoch)?;
        let label = st.found.get(ip).cloned().or_else(|| {
            ip.parse::<Ipv4Addr>()
                .ok()
                .and_then(|addr| st.tail.peers.get(&addr))
                .map(|p| p.name.clone())
                .filter(|s| !s.is_empty())
        });
        if let Some(old) = previous {
            ensure!(
                !st.cfg.devices.contains_key(ip)
                    && st.cfg.devices.get(&old).is_some_and(|dev| dev.pin == id),
                "设备记录已变化"
            );
            if let Some(c) = st.ai.remove(&old) {
                c.close(0u32.into(), b"moved")
            }
            let dev = st.cfg.devices.remove(&old).unwrap();
            st.cfg.devices.insert(ip.into(), dev);
        }
        let dev = st.cfg.devices.entry(ip.into()).or_default();
        ensure!(dev.pin == d.pin || dev.pin == id);
        dev.pin = id;
        dev.recent = now();
        if dev.name.is_empty() {
            dev.name = label.unwrap_or_else(|| ip.into())
        }
        st.save();
        st.note(format!("连接 {ip}"));
        Ok((c, v))
    }
    async fn host(&self, c: Connection, admission: (u64, Option<u64>)) -> Result<()> {
        let allowed =
            |st: &State| st.admission(c.remote_address(), c.local_ip()) == Some(admission);
        ensure!(allowed(&self.st.lock().unwrap()));
        let (id, code) = timeout(Duration::from_secs(5), self.key.auth(&c, false)).await??;
        let (tx, rx) = timeout(Duration::from_secs(5), c.accept_bi()).await??;
        let (q, _) = timeout(Duration::from_secs(5), read(rx, 0)).await??;
        ensure!(q["op"] == "open");
        let ai = q["ai"] == true;
        let known = self.st.lock().unwrap().cfg.grants.get(&id).cloned();
        ensure!(!ai || known.as_ref().is_some_and(|g| g.ai));
        let before = known.clone();
        let addr = c.remote_address().ip();
        let mut g = if known.as_ref().is_some_and(|g| g.auto) && q["pair"] == false {
            known.unwrap()
        } else {
            self.ask_for(
                format!(
                    "{} 请求{}查看本机 · 核对码 {code} · 身份 {}",
                    addr,
                    if ai { " AI " } else { "" },
                    &id[..10]
                ),
                known.unwrap_or_default(),
                true,
                admission.1,
                Some(admission.0),
            )
            .await?
        };
        if g.temporary {
            g = Grant {
                temporary: true,
                ..Default::default()
            };
        }
        ensure!(!ai || g.ai);
        {
            let mut st = self.st.lock().unwrap();
            #[cfg(all(target_os = "macos", not(test)))]
            st.refresh_permissions(Some(stream::permissions()));
            ensure!(allowed(&st) && st.cfg.grants.get(&id) == before.as_ref());
            ensure!(st.incoming.is_empty(), "本机正在被控制");
            if !g.temporary {
                st.cfg.grants.insert(id.clone(), g.clone());
            }
            if st.permissions.is_some_and(|p| p & 2 == 0) {
                g = Grant {
                    auto: g.auto,
                    temporary: g.temporary,
                    ai: g.ai,
                    ..Default::default()
                };
            }
            g.files &= !ai && q["files"] == true;
            if g.files {
                st.file_peer = Some(c.clone());
            }
            st.save();
            st.note(format!("接受 {addr} AI={ai}"));
            let access = IncomingAccess {
                ai,
                control: (!ai && g.control) || (g.ai && g.write),
            };
            st.incoming.insert(id.clone(), (c.clone(), access));
        }
        let r = self.session(&c, tx, &g, ai).await;
        c.close(0u32.into(), b"ended");
        let mut st = self.st.lock().unwrap();
        if st
            .incoming
            .get(&id)
            .is_some_and(|(old, _)| old.stable_id() == c.stable_id())
        {
            st.file_peer = None;
            st.incoming.remove(&id);
        }
        r
    }
    async fn session(
        &self,
        c: &Connection,
        tx: quinn::SendStream,
        g: &Grant,
        ai: bool,
    ) -> Result<()> {
        send(
            tx,
            &json!({"grant":g,"os":std::env::consts::OS,"clipboard_sync":!ai,"file_drag":!ai && g.control && g.files,"workbench":1,"turn_permissions":true,"connection_access":!ai && g.ai && !g.temporary}),
            &[],
        )
        .await?;

        // Each role owns its own display, pointer tokens, input worker and deadlines.
        let (manual, rx) = tokio::sync::mpsc::channel(32);
        let screen = drag::Screen::default();
        let (files, frx) = tokio::sync::mpsc::channel(2);
        if !ai && g.files {
            tokio::spawn(transfer::consume(
                self.clone(),
                c.clone(),
                frx,
                if g.control {
                    Some(screen.clone())
                } else {
                    None
                },
            ));
        }
        let primary = self.lane(c, g, ai, false, rx, screen);
        tokio::pin!(primary);
        let mut assistant: Option<(String, tokio::sync::mpsc::Sender<Request>)> = None;
        let mut worker: std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<()>> + Send + '_>,
        > = Box::pin(std::future::pending());
        loop {
            let (tx, rx) = tokio::select! {
                r=&mut primary=>return r,
                _=&mut worker=>{assistant=None;worker=Box::pin(std::future::pending());continue},
                r=c.accept_bi()=>r?,
            };
            let mut body = rx;
            let q = timeout(Duration::from_secs(5), header(&mut body)).await??;
            if q["op"] == "file" {
                if !ai && g.files && q.get("assistant").is_none() {
                    if let Err(e) = files.try_send((tx, q, body)) {
                        send(e.into_inner().0, &json!({"error":"文件队列忙"}), &[]).await?;
                    }
                } else {
                    send(tx, &json!({"error":"未授权文件传输"}), &[]).await?;
                }
                continue;
            }
            timeout(Duration::from_secs(5), body.read_to_end(0)).await??;
            let role = q.get("assistant");
            let dest = if let Some(role) = role {
                let id = role.as_str().unwrap_or_default();
                if ai || !g.ai || id.is_empty() || id.len() > 64 {
                    send(tx, &json!({"error":"未授权 AI"}), &[]).await?;
                    continue;
                }
                if q["op"] == "stop" && assistant.is_none() {
                    send(tx, &json!({"ok":true}), &[]).await?;
                    continue;
                }
                if q["op"] == "begin" && assistant.is_none() {
                    let (sender, rx) = tokio::sync::mpsc::channel(1);
                    assistant = Some((id.to_owned(), sender));
                    let mut grant = g.clone();
                    match q["mode"].as_str() {
                        Some("read") => grant.write = false,
                        Some("confirm") => grant.unattended_write = false,
                        _ => {} // Legacy clients retain only their existing host grant.
                    }
                    let connection_access = q["connection_access"] == true && !g.temporary;
                    let cfg = self.st.lock().unwrap().cfg.browser.clone();
                    let use_browser = g.browser && cfg.enabled && cfg.selected().is_some();
                    let use_cua = self.st.lock().unwrap().cfg.cua && cua::installed();
                    let delegation = self.st.lock().unwrap().cfg.delegation;
                    let plugins = local::plugin_names(&self.st.lock().unwrap().cfg.plugins, &grant);
                    let local_caps = local::capabilities(&grant);
                    worker = Box::pin(async move {
                        self.lane(c, &grant, true, connection_access, rx, Default::default())
                            .await
                    });
                    send(
                        tx,
                        &json!({"ok":true,"plugins":plugins,"delegation":delegation,"local":local_caps,"browser":use_browser,"cuaExtended":use_cua,"cua":use_cua,"desktop":std::env::consts::OS,"files":g.files,"commands":g.commands,"connection_access":connection_access,"confirm":!g.unattended_write || q["mode"]=="confirm"}),
                        &[],
                    )
                    .await?;
                    continue;
                }
                let Some((_, sender)) = assistant.as_ref().filter(|(key, _)| key == id) else {
                    send(tx, &json!({"error":"AI 会话已结束，请重新授权"}), &[]).await?;
                    continue;
                };
                if q["op"] == "stop" {
                    assistant = None;
                    worker = Box::pin(std::future::pending());
                    send(tx, &json!({"ok":true}), &[]).await?;
                    continue;
                }
                sender
            } else {
                &manual
            };
            if let Err(e) = dest.try_send((tx, q, Instant::now())) {
                send(e.into_inner().0, &json!({"error":"请求队列已满"}), &[]).await?;
            }
        }
    }
    async fn lane(
        &self,
        c: &Connection,
        g: &Grant,
        ai: bool,
        connection_access: bool,
        mut requests: tokio::sync::mpsc::Receiver<Request>,
        screen: drag::Screen,
    ) -> Result<()> {
        let mut video = video::Video::new();
        let mut snapshot = desktop::Snapshot::default();
        let mut web: Option<browser::Runtime> = None;
        let mut runtime: Option<cua::Runtime> = None;
        let mut sync = clipboard::SyncState::default();
        let mut meta = V::Null;
        let mut age = Instant::now();
        let mut index = 0;
        let start = Instant::now();
        let (input_tx, input_rx) =
            std::sync::mpsc::channel::<(V, V, oneshot::Sender<Result<()>>)>();
        let conn = c.clone();
        std::thread::spawn(move || {
            let mut dev: Option<enigo::Enigo> = None;
            while let Ok((q, m, reply)) = input_rx.recv() {
                if reply.is_closed() || conn.close_reason().is_some() {
                    break;
                }
                let r = (|| -> Result<()> {
                    if q["op"] == "release" {
                        if let Some(mut e) = dev.take() {
                            use enigo::*;
                            for b in [Button::Left, Button::Right, Button::Middle] {
                                let _ = e.button(b, Direction::Release);
                            }
                        }
                        return Ok(());
                    }
                    if dev.is_none() {
                        dev = Some(enigo::Enigo::new(&Default::default())?)
                    }
                    input(dev.as_mut().unwrap(), &q, &m)
                })();
                if r.is_err() {
                    if let Some(e) = dev.as_mut() {
                        use enigo::*;
                        for b in [Button::Left, Button::Right, Button::Middle] {
                            let _ = e.button(b, Direction::Release);
                        }
                    }
                    dev = None
                }
                let _ = reply.send(r);
            }
            if let Some(mut e) = dev {
                use enigo::*;
                for b in [Button::Left, Button::Right, Button::Middle] {
                    let _ = e.button(b, Direction::Release);
                }
            }
        });
        loop {
            // Connection-scoped workers are dropped by stop or the enclosing QUIC session.
            if !ai && g.files {
                screen.update(index, &meta, age);
            }
            video.start(index, &meta);
            let (tx, q, queued) = tokio::select! {
                done=video.complete()=>{
                    video.publish(done,&mut meta,&mut age).await?;
                    continue
                },
                r=requests.recv()=>r.context("closed")?,
                _=tokio::time::sleep(Duration::from_secs(90)),if !connection_access=>bail!("session timeout"),
            };
            let op = s(&q, "op");
            if !ai && op == "frame" {
                video.request(tx, q).await?;
                continue;
            }
            if !ai && matches!(op, "select_display" | "pause_video") {
                screen.update(index, &V::Null, age);
                video.reset();
                meta = V::Null;
                if g.control {
                    let (reply, wait) = oneshot::channel();
                    let _ = input_tx.send((json!({"op":"release"}), V::Null, reply));
                    let _ = wait.await;
                }
            }
            if !ai && !matches!(op, "ping" | "pause_video" | "select_display") {
                video.queue_ms = video.queue_ms.max(queued.elapsed().as_millis());
            }
            ensure!(!ai || connection_access || start.elapsed().as_secs() < 900);
            let result = async {
                if ai {
                    ensure!(
                        mcp::remote(op)
                            || (q["assistant"].is_string()
                                && (op.starts_with("browser_")
                                    || matches!(
                                        op,
                                        "cua_windows"
                                            | "cua_inspect"
                                            | "cua_act"
                                            | "inspect_ui"
                                            | "windows"
                                            | "act_ui"
                                            | "delegate_task"
                                            | "local_plugin"
                                            | "local_task"
                                            | "diagnose"
                                            | "file_text"
                                            | "run_command"
                                    )))
                    );
                    self.st.lock().unwrap().note(format!("AI · {op}"))
                }
                if op.starts_with("browser_") {
                    let cfg = self.st.lock().unwrap().cfg.browser.clone();
                    ensure!(
                        ai && q["assistant"].is_string() && cfg.enabled,
                        "未授权浏览器"
                    );
                    let confirm = browser::authorize(&q, g)?;
                    if web.is_none() {
                        web = Some(browser::Runtime::start(&cfg).await?)
                    }
                    let browser = web.as_mut().unwrap();
                    if confirm {
                        let title = browser.preview(&q).await?;
                        tokio::select! {_=c.closed()=>bail!("closed"),ans=self.ask(title,Grant::default(),false)=>{ans?;}}
                    }
                    ensure!(c.close_reason().is_none());
                    return browser.run(&q).await;
                }
                if op.starts_with("cua_") {
                    ensure!(
                        ai && q["assistant"].is_string() && self.st.lock().unwrap().cfg.cua,
                        "被控端未启用内置 Cua Driver"
                    );
                }
                let mut out = json!({"ok":true});
                match op {
                    "local_plugin" if ai && q["assistant"].is_string() => {
                        let steps = self
                            .st
                            .lock()
                            .unwrap()
                            .cfg
                            .plugins
                            .get(s(&q, "name"))
                            .cloned()
                            .context("插件不存在")?;
                        out = local::approved(self, c, g, &json!({"steps":steps})).await?;
                    }
                    "delegate_task" if ai && q["assistant"].is_string() => {
                        ensure!(
                            self.st.lock().unwrap().cfg.delegation,
                            "被控端未授权本机 Agent"
                        );
                        tokio::select! {
                            _=c.closed()=>bail!("closed"),
                            result=timeout(Duration::from_secs(225),local::delegate(self,c,g,&q))=>out=result.context("委派超时，请核验已执行操作")??,
                        }
                    }
                    "local_task" if ai && q["assistant"].is_string() => {
                        out = local::approved(self, c, g, &q).await?
                    }
                    "diagnose" | "file_text" | "run_command" if ai => {
                        ensure!(
                            op != "run_command" || g.commands,
                            "目标端未开启 AI 命令执行"
                        );
                        let title = desktop::approval(&q, g.write, g.files)?;
                        tokio::select! {_=c.closed()=>bail!("closed"),ans=self.ask(title,Grant::default(),false)=>{ans?;}}
                        ensure!(c.close_reason().is_none());
                        out = desktop::run(&q).await?;
                    }
                    "cua_windows" | "cua_inspect" if ai => {
                        if runtime.is_none() {
                            runtime = Some(cua::Runtime::start().await?);
                        }
                        let rt = runtime.as_mut().unwrap();
                        out = rt.read(&q).await?;
                        if !rt.image.is_empty() {
                            return Ok((out, std::mem::take(&mut rt.image)));
                        }
                        if op == "cua_inspect"
                            && q["wait"] == "true"
                            && q["offset"].as_u64().unwrap_or(0) == 0
                        {
                            for _ in 0..3 {
                                if !out["rows"].as_array().is_some_and(Vec::is_empty) {
                                    break;
                                }
                                tokio::time::sleep(Duration::from_millis(250)).await;
                                out = rt.read(&q).await?;
                            }
                        }
                    }
                    "inspect_ui" if ai => {
                        snapshot = desktop::Snapshot::default();
                        out = snapshot.page(&q, accessibility(&q, c).await?)?;
                    }
                    "windows" if ai => out = accessibility(&q, c).await?,
                    "get_ui_tree" | "find_element" if ai => out = accessibility(&q, c).await?,
                    "list_displays" => out = displays()?,
                    "get_screen_info" => out = geometry(index)?,
                    "select_display" => {
                        let i = num(&q, "index")?;
                        out = geometry(i)?;
                        index = i;
                        meta = V::Null
                    }
                    "screenshot" | "screenshot_region" => {
                        let request = q.clone();

                        let (mut m, b) =
                            tokio::task::spawn_blocking(move || shot(index, &request)).await??;
                        if meta["id"] != m["id"] || meta["pixels"] != m["pixels"] || ai {
                            m["token"] = json!(B64.encode(random()?))
                        } else {
                            m["token"] = meta["token"].clone()
                        }
                        meta = m.clone();
                        age = Instant::now();
                        return Ok((m, b));
                    }
                    "ping" | "pause_video" if !ai => {}
                    "clipboard_sync" => {
                        ensure!(g.can_sync(ai) && c.close_reason().is_none(), "无同步权限");
                        out = sync.respond(&q)?;
                    }
                    "clipboard" => {
                        ensure!(!ai && g.clip);
                        let mut cb = arboard::Clipboard::new()?;
                        if let Some(t) = q["text"].as_str() {
                            ensure!(t.len() < 65536);
                            cb.set_text(t.to_owned())?
                        }
                        let t = cb.get_text()?;
                        ensure!(t.len() < 65536);
                        out = json!({"text":t})
                    }
                    _ => {
                        ensure!(if ai { g.write } else { g.control }, "无操作权限");
                        let mut action = q.clone();
                        if ai && matches!(op, "act_ui" | "cua_act") {
                            action["element"] = if op == "cua_act" {
                                runtime.as_mut().context("请先读取 Cua 控件")?.resolve(&q)?
                            } else {
                                snapshot.resolve(&q)?
                            };
                            ensure!(q
                                .get("text")
                                .is_none_or(|t| t.as_str().is_some_and(|v| v.len() <= 4096)));
                        }
                        if ai && !g.unattended_write {
                            action.as_object_mut().unwrap().remove("assistant");
                            let mut shown = action.clone();
                            if op == "cua_act" {
                                shown["element"].as_object_mut().unwrap().remove("token");
                                shown.as_object_mut().unwrap().remove("snapshot");
                            }
                            let detail = serde_json::to_string(&shown)?;
                            ensure!(
                                detail.chars().count() <= 500,
                                "请缩短操作内容以完整显示授权请求"
                            );
                            tokio::select! {_=c.closed()=>bail!("closed"),ans=self.ask(format!("允许 AI 执行 {op}？\n{detail}"),Grant::default(),false)=>{ans?;}}
                        }
                        ensure!(c.close_reason().is_none());
                        if ai && op == "cua_act" {
                            ensure!(self.st.lock().unwrap().cfg.cua, "Cua Driver 已停用");
                            return Ok((
                                runtime
                                    .as_mut()
                                    .context("Cua 会话已结束")?
                                    .act(&action)
                                    .await?,
                                vec![],
                            ));
                        }
                        if ai && op == "act_ui" {
                            let result = accessibility(&action, c).await?;
                            if let Some(query) = action["query"].as_str() {
                                let read = json!({"op":"inspect_ui","query":query});
                                let observed =
                                    async { snapshot.page(&read, accessibility(&read, c).await?) };
                                let mut page = match timeout(Duration::from_secs(4), observed).await
                                {
                                    Ok(Ok(page)) => page,
                                    _ => {
                                        json!({"observation":"unavailable; verify before further input"})
                                    }
                                };
                                page["actionSent"] = result;
                                return Ok((page, vec![]));
                            }
                            return Ok((result, vec![]));
                        }
                        if ai && matches!(op, "click_element" | "focus_window") {
                            return Ok((accessibility(&q, c).await?, vec![]));
                        }
                        if !matches!(op, "release" | "type_text" | "press_key" | "hotkey") {
                            ensure!(
                                meta.is_object()
                                    && q["token"] == meta["token"]
                                    && age.elapsed().as_secs() < 30,
                                "请重新截图"
                            );
                            let cur = geometry(index)?;
                            for k in ["id", "width", "height", "x", "y", "scale"] {
                                ensure!(cur[k] == meta[k], "显示器已变化")
                            }
                        }
                        let (tx, rx) = oneshot::channel();
                        input_tx
                            .send((q.clone(), meta.clone(), tx))
                            .map_err(|_| anyhow::anyhow!("input"))?;
                        rx.await??;
                    }
                }
                Ok::<_, anyhow::Error>((out, vec![]))
            };
            let response = result.await;
            let (v, b) = response.unwrap_or_else(|e| (json!({"error":e.to_string()}), vec![]));
            send(tx, &v, &b).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_sync_requires_explicit_manual_grants() {
        let mut g: Grant = serde_json::from_value(json!({"control":true,"clip":true})).unwrap();
        assert!(!g.can_sync(false));
        g.clip_sync = true;
        assert!(g.can_sync(false));
        assert!(!g.can_sync(true));
        assert!(!Grant {
            temporary: true,
            ..g.clone()
        }
        .can_sync(false));
        assert!(!Grant {
            control: false,
            ..g.clone()
        }
        .can_sync(false));
        assert!(!Grant { clip: false, ..g }.can_sync(false));
        assert!(!mcp::remote("clipboard_sync"));
    }
    #[test]
    fn private_admission() -> Result<()> {
        let mut st = State::default();
        st.cfg = serde_json::from_str(r#"{"sharing":true}"#)?;
        st.change_role(Role::Receiver);
        st.tail = tailscale::Network::parse(
            &json!({"BackendState":"Running","TailscaleIPs":["100.64.1.1"],"Peer":{"a":{"TailscaleIPs":["100.64.1.2"]}}}),
        );
        let local = Some("100.64.1.1".parse()?);
        let remote = "100.64.1.2:47931".parse()?;
        let lan: SocketAddr = "192.168.0.2:47931".parse()?;
        assert!(st.admission(remote, local).is_none());
        st.share_tail(true)?;
        let before = st.admission(remote, local).unwrap();
        assert!(st.admission(remote, None).is_none());
        assert!(st.admission(remote, Some(lan.ip())).is_none());
        assert!(st.admission(lan, local).is_none());
        for ip in ["100.64.1.3:47931", "8.8.8.8:47931"] {
            assert!(st.admission(ip.parse()?, local).is_none())
        }
        st.share_tail(false)?;
        assert!(st.admission(remote, local).is_none());
        assert!(st.admission(lan, None).is_some());
        st.share_tail(true)?;
        assert_ne!(st.admission(remote, local), Some(before));
        st.cfg.sharing = false;
        assert!(st.admission(remote, local).is_none());
        assert!(st.share_tail(true).is_err());
        Ok(())
    }
    fn node() -> Result<Agent> {
        let ep = endpoint("127.0.0.1:0".parse()?)?;
        let mut state = State::default();
        state.change_role(Role::Receiver);
        Ok(Agent {
            ep,
            key: Arc::new(Identity::new(&random()?)?),
            st: Arc::new(Mutex::new(state)),
        })
    }
    #[tokio::test]
    #[ignore = "requires a running Tailscale client"]
    async fn local_private_session() -> Result<()> {
        let mut host = node()?;
        host.ep = endpoint(([0, 0, 0, 0], 0).into())?;
        let mut client = node()?;
        client.ep = endpoint(([0, 0, 0, 0], 0).into())?;
        let mut net = tailscale::detect().await;
        let ip = net.ip.context("需要运行中的 Tailscale")?;
        // Simulate a listed peer using two ephemeral endpoints on this machine.
        net.peers.insert(ip, Default::default());
        {
            let mut st = host.st.lock().unwrap();
            st.tail = net;
            st.share_tail(true)?;
            st.cfg.grants.insert(
                client.key.id(),
                Grant {
                    auto: true,
                    files: true,
                    ..Default::default()
                },
            );
        }
        let peer = host.clone();
        let task = tokio::spawn(async move {
            let req = peer.ep.accept().await.context("listener")?;
            let ticket = peer
                .st
                .lock()
                .unwrap()
                .admission(req.remote_address(), req.local_ip())
                .context("admission")?;
            peer.host(req.await?, ticket).await
        });
        let c = client
            .ep
            .connect((ip, host.ep.local_addr()?.port()).into(), "localhost")?
            .await?;
        let (id, _) = client.key.auth(&c, true).await?;
        assert_eq!(id, host.key.id());
        rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        rpc(&c, json!({"op":"ping"})).await?;
        {
            let mut st = host.st.lock().unwrap();
            assert!(st.file_peer.is_some());
            st.share_tail(false)?;
            assert!(st.cfg.sharing && st.incoming.is_empty() && st.file_peer.is_none());
        }
        timeout(Duration::from_secs(3), c.closed()).await?;
        let _ = timeout(Duration::from_secs(3), task).await??;
        Ok(())
    }
    async fn pair(a: &Agent, b: &Agent) -> Result<(Connection, String)> {
        let peer = b.clone();
        tokio::spawn(async move {
            let c = peer.ep.accept().await.unwrap().await.unwrap();
            let ticket = peer
                .st
                .lock()
                .unwrap()
                .admission(c.remote_address(), c.local_ip())
                .unwrap();
            let _ = peer.host(c, ticket).await;
        });
        let c = a.ep.connect(b.ep.local_addr()?, "localhost")?.await?;
        let (id, code) = a.key.auth(&c, true).await?;
        assert_eq!(id, b.key.id());
        Ok((c, code))
    }
    #[tokio::test]
    async fn screen_only_preserves_trust_and_role_switch_disconnects() -> Result<()> {
        let a = node()?;
        let b = node()?;
        {
            let mut state = b.st.lock().unwrap();
            state.refresh_permissions(Some(1));
            state.cfg.grants.insert(
                a.key.id(),
                Grant {
                    auto: true,
                    control: true,
                    ai: true,
                    write: true,
                    files: true,
                    ..Default::default()
                },
            );
        }
        let (c, _) = pair(&a, &b).await?;
        let (response, _) = rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        for field in ["control", "write", "files"] {
            assert_eq!(response["grant"][field], false);
        }
        {
            let mut state = b.st.lock().unwrap();
            assert!(state.cfg.grants[&a.key.id()].control);
            state.change_role(Role::Unselected);
            assert!(state.incoming.is_empty() && !state.cfg.sharing);
        }
        timeout(Duration::from_secs(3), c.closed()).await?;
        Ok(())
    }
    #[tokio::test]
    async fn temporary_guest_is_read_only() -> Result<()> {
        let a = node()?;
        let b = node()?;
        let (c, _) = pair(&a, &b).await?;
        let answer = async {
            loop {
                if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                    p.reply
                        .send(Some(Grant {
                            temporary: true,
                            files: true,
                            control: true,
                            ai: true,
                            auto: true,
                            ..Default::default()
                        }))
                        .ok();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let (r, _) = timeout(Duration::from_secs(6), async {
            tokio::join!(rpc(&c, json!({"op":"open","pair":true})), answer)
        })
        .await?;
        let g = r?.0["grant"].clone();
        assert_eq!(g["temporary"], true);
        for field in ["control", "files", "ai", "auto"] {
            assert_eq!(g[field], false);
        }
        assert!(b.st.lock().unwrap().cfg.grants.is_empty());
        let peer = b.st.lock().unwrap().incoming_peer().unwrap();
        assert_eq!(peer["control"], false);
        assert_eq!(peer["ip"], "127.0.0.1");
        assert!(peer["name"].is_null());
        assert!(rpc(&c, json!({"op":"file","action":"offer"}))
            .await
            .is_err());
        Ok(())
    }
    #[tokio::test]
    #[ignore = "explicit loopback throughput measurement"]
    async fn transfer_baseline() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                auto: true,
                files: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        for binary in [false, true] {
            let offer = json!({"op":"file","action":"offer","transfer":"bench","name":"benchmark.bin","size":8<<20});
            let answer = async {
                loop {
                    if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                        p.reply.send(Some(Grant::default())).ok();
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let (accepted, _) = tokio::join!(rpc(&c, offer), answer);
            accepted?;
            let data = vec![
                7;
                if binary {
                    transfer::WINDOW
                } else {
                    transfer::BLOCK
                }
            ];
            let started = Instant::now();
            for _ in 0..(8 << 20) / data.len() {
                let hashes = transfer::digests(&data);
                if binary {
                    rpc_bytes(
                        &c,
                        json!({"op":"file","action":"batch","transfer":"bench","digests":hashes}),
                        &data,
                    )
                    .await?;
                } else {
                    rpc(&c,json!({"op":"file","action":"chunk","transfer":"bench","digest":hashes[0],"data":B64.encode(&data)})).await?;
                }
            }
            eprintln!(
                "binary={binary} {:.2} MiB/s",
                8. / started.elapsed().as_secs_f64()
            );
            rpc(
                &c,
                json!({"op":"file","action":"cancel","transfer":"bench"}),
            )
            .await?;
        }
        Ok(())
    }
    #[tokio::test]
    async fn drag_export_prompts_once_for_multiple_windows() -> Result<()> {
        let a = node()?;
        let b = node()?;
        let (c, _) = pair(&a, &b).await?;
        let path = std::env::current_dir()?
            .join("target")
            .join(format!("drag-src-{}", now()));
        std::fs::write(&path, vec![9; transfer::WINDOW + 7])?;
        let answer = async {
            loop {
                if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                    p.reply.send(Some(Grant::default())).ok();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let result = timeout(Duration::from_secs(6), async {
            tokio::join!(drag::exercise_export(&b, &c, path.clone()), answer)
        })
        .await;
        std::fs::remove_file(path)?;
        result?.0
    }
    #[tokio::test]
    async fn file_transfer_is_confirmed_and_checked() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                auto: true,
                files: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        let (caps, _) = rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        assert_eq!(caps["file_drag"], false);
        for action in [
            "drop_probe",
            "drag_probe",
            "drag_prepare",
            "drag_fetch",
            "drag_cancel",
        ] {
            assert!(
                rpc(&c, json!({"op":"file","action":action,"source":"forged"}))
                    .await
                    .is_err()
            );
        }
        assert!(rpc(&c,json!({"op":"file","action":"offer","transfer":"bad","name":"a.txt","size":0,"targetId":"forged"})).await.is_err());
        let name = format!(
            "test-{:016x}.txt",
            u64::from_le_bytes(random()?[..8].try_into()?)
        );
        let offer = json!({"op":"file","action":"offer","transfer":"a","name":name,"size":3});
        for mode in 0..5 {
            let answer = async {
                loop {
                    if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                        p.reply.send((mode > 0).then(Grant::default)).ok();
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let (r, _) = timeout(Duration::from_secs(6), async {
                tokio::join!(rpc(&c, offer.clone()), answer)
            })
            .await?;
            if mode == 0 {
                assert!(r.is_err());
                continue;
            }
            assert_eq!(r?.0["binary"], 1);
            let digest = B64.encode(ring::digest::digest(&ring::digest::SHA256, b"abc"));
            let chunk = json!({"op":"file","action":"chunk","transfer":"a","data":"YWJj","digest":if mode==1{""}else{&digest}});
            let res = if mode >= 3 {
                rpc_bytes(
                    &c,
                    json!({"op":"file","action":"batch","transfer":"a","digests":[digest]}),
                    if mode == 4 { b"xyz" } else { b"abc" },
                )
                .await
            } else {
                rpc(&c, chunk).await
            };
            if mode == 1 || mode == 4 {
                assert!(res.is_err());
                continue;
            }
            res?;
            rpc(&c, json!({"op":"file","action":"finish","transfer":"a"})).await?;
        }
        let mut count = 0;
        for entry in std::fs::read_dir("target/transfer-tests")? {
            let path = entry?.path();
            if path.to_string_lossy().contains(&name) {
                assert_eq!(path.extension().unwrap(), "txt");
                assert_eq!(std::fs::read(&path)?, b"abc");
                std::fs::remove_file(path)?;
                count += 1;
            }
        }
        assert_eq!(count, 2);
        Ok(())
    }
    #[tokio::test]
    async fn consent_and_revoke() -> Result<()> {
        timeout(Duration::from_secs(8), async {
            let a = node()?;
            let b = node()?;
            let (c, code) = pair(&a, &b).await?;
            let answer = async {
                loop {
                    if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                        assert!(p.title.contains(&code));
                        assert!(!p.grant.control);
                        p.reply.send(Some(Grant::default())).ok();
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let (r, _) = tokio::join!(rpc(&c, json!({"op":"open","ai":false,"pair":true})), answer);
            assert_eq!(r?.0["grant"]["control"], false);
            for op in ["clipboard", "click", "type_text", "focus_window"] {
                assert!(rpc(&c, json!({"op":op})).await.is_err())
            }
            assert!(b.st.lock().unwrap().cfg.grants.contains_key(&a.key.id()));
            b.st.lock().unwrap().stop();
            assert!(b.st.lock().unwrap().incoming_peer().is_none());
            c.closed().await;
            assert!(rpc(&c, json!({"op":"screenshot"})).await.is_err());
            Ok::<_, anyhow::Error>(())
        })
        .await?
    }
    #[tokio::test]
    async fn unpaired_ai_rejected() -> Result<()> {
        let a = node()?;
        let b = node()?;
        let (c, _) = pair(&a, &b).await?;
        assert!(timeout(
            Duration::from_secs(3),
            rpc(&c, json!({"op":"open","ai":true}))
        )
        .await?
        .is_err());
        assert!(b.st.lock().unwrap().incoming.is_empty());
        Ok(())
    }
    #[tokio::test]
    async fn ai_view_only() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                ai: true,
                auto: true,
                control: true,
                clip: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        rpc(&c, json!({"op":"open","ai":true,"pair":false})).await?;
        let peer = b.st.lock().unwrap().incoming_peer().unwrap();
        assert_eq!(peer["ai"], true);
        assert_eq!(peer["control"], false);
        for op in ["click", "type_text", "clipboard", "frame", "down", "shell"] {
            assert!(rpc(&c, json!({"op":op})).await.is_err())
        }
        Ok(())
    }
    #[tokio::test]
    async fn shared_roles() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                ai: true,
                auto: true,
                control: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        let (v, _) = rpc(&c, json!({"op":"open","pair":false})).await?;
        assert_eq!(v["workbench"], 1);
        {
            let mut st = b.st.lock().unwrap();
            st.cfg.devices.insert(
                "192.168.1.2".into(),
                Device {
                    pin: a.key.id(),
                    name: "Studio".into(),
                    ..Default::default()
                },
            );
            let peer = st.incoming_peer().unwrap();
            assert_eq!(peer["control"], true);
            assert_eq!(peer["name"], "Studio");
        }
        rpc(&c, json!({"op":"begin","assistant":"one"})).await?;
        for op in ["type_text", "clipboard", "frame", "release"] {
            assert!(rpc(&c, json!({"op":op,"assistant":"one"})).await.is_err());
        }
        rpc(&c, json!({"op":"pause_video"})).await?;
        rpc(&c, json!({"op":"stop","assistant":"one"})).await?;
        assert!(rpc(&c, json!({"op":"begin","assistant":null}))
            .await
            .is_err());
        assert!(rpc(&c, json!({"op":"get_screen_info","assistant":"one"}))
            .await
            .is_err());
        Ok(())
    }
    #[tokio::test]
    async fn connection_access_preserves_scope_and_stop() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                ai: true,
                auto: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        let (info, _) = rpc(&c, json!({"op":"open","pair":false})).await?;
        assert_eq!(info["connection_access"], true);
        let (ack, _) = rpc(
            &c,
            json!({"op":"begin","assistant":"long","mode":"auto","connection_access":true}),
        )
        .await?;
        assert_eq!(ack["connection_access"], true);
        assert!(rpc(&c, json!({"op":"type_text","assistant":"long"}))
            .await
            .is_err());
        rpc(&c, json!({"op":"stop","assistant":"long"})).await?;
        assert!(rpc(&c, json!({"op":"get_screen_info","assistant":"long"}))
            .await
            .is_err());
        let (old, _) = rpc(&c, json!({"op":"begin","assistant":"short"})).await?;
        assert_eq!(old["connection_access"], false);
        Ok(())
    }
    #[tokio::test]
    async fn local_task_roundtrip() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                auto: true,
                ai: true,
                write: true,
                files: true,
                unattended_write: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        let (ack, _) = rpc(&c, json!({"op":"begin","assistant":"a","mode":"read"})).await?;
        assert_eq!(ack["files"], true);
        assert_eq!(ack["local"]["version"], 1);
        assert!(!ack["local"]["actions"].to_string().contains("create"));
        assert!(!mcp::remote("local_task"));
        assert!(!mcp::remote("delegate_task"));
        assert!(rpc(
            &c,
            json!({"op":"delegate_task","assistant":"a","goal":"test"})
        )
        .await
        .is_err());
        assert!(rpc(
            &c,
            json!({"op":"local_plugin","assistant":"a","name":"missing"})
        )
        .await
        .is_err());
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "rpc-{}-{}",
                std::process::id(),
                crate::diagnostics::trace()
            ));
        let q = json!({"op":"local_task","assistant":"a","steps":[{"action":"create","path":path,"text":"hello"},{"action":"read","path":path}]});
        assert!(rpc(&c, q.clone()).await.is_err());
        assert!(!path.exists());
        rpc(&c, json!({"op":"stop","assistant":"a"})).await?;
        rpc(&c, json!({"op":"begin","assistant":"a","mode":"auto"})).await?;
        let approve = async {
            loop {
                if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                    assert!(p.title.contains("hello") && p.title.contains("读取文本"));
                    assert!(!path.exists());
                    p.reply.send(Some(Grant::default())).ok();
                    break;
                }
                tokio::task::yield_now().await;
            }
        };
        let (reply, approval) = tokio::join!(rpc(&c, q), timeout(Duration::from_secs(5), approve));
        let (out, _) = reply?;
        approval?;
        assert_eq!(out["results"][1]["result"]["text"], "hello", "{out}");
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[tokio::test]
    async fn plugin_permissions_and_delegation_stop() -> Result<()> {
        let a = node()?;
        let b = node()?;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "plugin-{}-{}",
                std::process::id(),
                crate::diagnostics::trace()
            ));
        {
            let mut st = b.st.lock().unwrap();
            st.cfg.grants.insert(
                a.key.id(),
                Grant {
                    auto: true,
                    ai: true,
                    write: true,
                    files: true,
                    unattended_write: true,
                    ..Default::default()
                },
            );
            st.cfg.delegation = true;
            st.cfg.plugins.insert("fixture".into(),json!([{"action":"create","path":path,"text":"sample"},{"action":"read","path":path}]));
        }
        let (c, _) = pair(&a, &b).await?;
        rpc(&c, json!({"op":"open","pair":false,"files":true})).await?;
        let plugin = json!({"assistant":"a","op":"local_plugin","name":"fixture"});
        let (ack, _) = rpc(&c, json!({"op":"begin","assistant":"a","mode":"read"})).await?;
        assert_eq!(ack["plugins"], json!([]));
        assert!(rpc(&c, plugin.clone()).await.is_err());
        rpc(&c, json!({"op":"stop","assistant":"a"})).await?;
        let (ack, _) = rpc(&c, json!({"op":"begin","assistant":"a","mode":"auto"})).await?;
        assert_eq!(ack["plugins"], json!(["fixture"]));
        assert_eq!(ack["delegation"], true);
        for allow in [false, true] {
            let respond = async {
                loop {
                    if let Some(p) = b.st.lock().unwrap().prompts.pop() {
                        assert!(p.title.contains("sample") && !path.exists());
                        p.reply.send(allow.then(Grant::default)).ok();
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            };
            let (result, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(rpc(&c, plugin.clone()), respond)
            })
            .await?;
            if allow {
                assert_eq!(result?.0["results"][1]["result"]["text"], "sample");
                std::fs::remove_file(&path)?;
            } else {
                assert!(result.is_err() && !path.exists());
            }
        }
        let client = c.clone();
        let pending = tokio::spawn(async move {
            rpc(
                &client,
                json!({"op":"delegate_task","assistant":"a","goal":"fixture goal"}),
            )
            .await
        });
        timeout(Duration::from_secs(5), async {
            while b.st.lock().unwrap().prompts.is_empty() {
                tokio::task::yield_now().await
            }
        })
        .await?;
        rpc(&c, json!({"op":"stop","assistant":"a"})).await?;
        let prompt = b.st.lock().unwrap().prompts.pop().unwrap();
        assert!(prompt.title.contains("fixture goal") && prompt.reply.is_closed());
        assert!(timeout(Duration::from_secs(5), pending).await??.is_err());
        rpc(&c, json!({"op":"ping"})).await?;
        Ok(())
    }
    #[tokio::test]
    async fn takeover_cancels_pending_approval() -> Result<()> {
        let a = node()?;
        let b = node()?;
        b.st.lock().unwrap().cfg.grants.insert(
            a.key.id(),
            Grant {
                auto: true,
                ai: true,
                write: true,
                unattended_write: true,
                ..Default::default()
            },
        );
        let (c, _) = pair(&a, &b).await?;
        rpc(&c, json!({"op":"open","pair":false})).await?;
        rpc(&c, json!({"op":"begin","assistant":"read","mode":"read"})).await?;
        assert!(rpc(&c, json!({"op":"type_text","assistant":"read"}))
            .await
            .is_err());
        for op in ["run_command", "file_text", "act_ui"] {
            assert!(rpc(
                &c,
                json!({"op":op,"assistant":"read","command":"echo test"})
            )
            .await
            .is_err());
        }
        rpc(&c, json!({"op":"stop","assistant":"read"})).await?;
        let (ack, _) = rpc(&c, json!({"op":"begin","assistant":"run","mode":"confirm"})).await?;
        assert_eq!(ack["confirm"], true);
        assert_eq!(ack["commands"], false);
        assert!(rpc(
            &c,
            json!({"op":"run_command","assistant":"run","command":"echo test"})
        )
        .await
        .is_err());
        let client = c.clone();
        let pending =
            tokio::spawn(
                async move { rpc(&client, json!({"op":"click","assistant":"run"})).await },
            );
        timeout(Duration::from_secs(3), async {
            while b.st.lock().unwrap().prompts.is_empty() {
                tokio::task::yield_now().await
            }
        })
        .await?;
        rpc(&c, json!({"op":"ping"})).await?;
        rpc(&c, json!({"op":"stop","assistant":"run"})).await?;
        assert!(b.st.lock().unwrap().prompts[0].reply.is_closed());
        assert!(timeout(Duration::from_secs(3), pending).await??.is_err());
        rpc(&c, json!({"op":"ping"})).await?;
        Ok(())
    }
    #[test]
    fn coordinate_mapping() -> Result<()> {
        let m = json!({"width":1792,"height":1120,"x":-1792,"y":-1120,"pixels":[3584,2240]});
        assert_eq!(
            point(&m, &json!({"x":1792,"y":1120}), "x", "y")?,
            (-896, -560)
        );
        assert!(point(&m, &json!({"x":3584,"y":0}), "x", "y").is_err());
        Ok(())
    }
    #[test]
    fn scope() {
        assert!(!lan("8.8.8.8:80".parse().unwrap()));
        assert!(lan("192.168.1.1:47931".parse().unwrap()));
        assert!(!mcp::remote("clipboard"));
        assert!(!mcp::remote("open"));
    }
}

#[test]
fn rescan_only_resets_discovery_results() {
    let mut st = State::default();
    st.role = Role::Controller;
    st.cfg.devices.insert("10.0.0.2".into(), Device::default());
    st.found.insert("10.0.0.3".into(), "Mac".into());
    st.request_scan();
    st.request_scan();
    assert!(st.rescan && st.scanning());
    st.begin_scan();
    assert!(!st.rescan && st.scanning() && st.found.is_empty());
    assert!(!st.cfg.sharing && st.cfg.devices.contains_key("10.0.0.2"));
    st.scan_started = Some(Instant::now() - Duration::from_secs(4));
    assert!(!st.scanning() && st.browsing());
}

#[test]
fn discovery_tracks_current_lan_addresses() {
    let mut services = Services::default();
    let local = [Ipv4Addr::new(192, 168, 1, 1)];
    let peer = Ipv4Addr::new(192, 168, 1, 2);
    let link = Ipv4Addr::new(169, 254, 1, 2);
    services.0.insert(
        "a".into(),
        (
            "Mac".into(),
            vec![
                local[0],
                peer,
                Ipv4Addr::LOCALHOST,
                Ipv4Addr::new(8, 8, 8, 8),
            ],
        ),
    );
    assert_eq!(
        services.visible(&local),
        BTreeMap::from([(peer.to_string(), "Mac".into())])
    );
    services.0.insert("a".into(), ("Mac".into(), vec![link]));
    assert_eq!(
        services.visible(&local),
        BTreeMap::from([(link.to_string(), "Mac".into())])
    );
    services.0.insert("b".into(), ("PC".into(), vec![link]));
    services.0.remove("a");
    assert_eq!(services.visible(&local)[&link.to_string()], "PC");
    services.0.remove("b");
    assert!(services.visible(&local).is_empty());
}

#[test]
fn roles_and_permissions() -> Result<()> {
    let mut st = State::default();
    st.cfg = serde_json::from_str(r#"{"sharing":true,"tailscale_sharing":true}"#)?;
    let ip = "192.168.1.2:47931".parse()?;
    assert!(!st.cfg.sharing && !st.cfg.tailscale_sharing && st.admission(ip, None).is_none());
    st.change_role(Role::Controller);
    let epoch = st.epoch;
    st.require_controller(epoch)?;
    assert!(st.admission(ip, None).is_none());
    st.refresh_permissions(Some(0));
    st.change_role(Role::Receiver);
    assert!(st.admission(ip, None).is_none() && st.require_controller(st.epoch).is_err());
    st.refresh_permissions(Some(1));
    assert!(st.admission(ip, None).is_some());
    st.requested = false;
    st.refresh_permissions(Some(3));
    assert!(!st.cfg.sharing);
    st.change_role(Role::Controller);
    assert!(st.require_controller(epoch).is_err());
    Ok(())
}
