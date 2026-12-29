use crate::*;
use serde::Serialize;
use std::{collections::BTreeMap, net::Ipv4Addr, path::PathBuf};

#[derive(Default, Serialize, Debug, PartialEq, Eq, Clone, Copy)]
pub enum Status {
    #[default]
    Checking,
    Missing,
    Login,
    Stopped,
    Error,
    Running,
}

#[derive(Serialize, Default, PartialEq)]
pub struct Peer {
    pub name: String,
    dns: String,
    os: String,
    online: Option<bool>,
}

#[derive(Serialize, Default, PartialEq)]
pub struct Network {
    pub status: Status,
    pub ip: Option<Ipv4Addr>,
    pub name: String,
    pub peers: BTreeMap<Ipv4Addr, Peer>,
}

fn address(node: &V) -> Option<Ipv4Addr> {
    node["TailscaleIPs"]
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str()?.parse().ok())
        .find(|ip| wire::shared_range(*ip))
}

fn peer(node: &V) -> Peer {
    let dns = node["DNSName"]
        .as_str()
        .unwrap_or_default()
        .trim_end_matches('.');
    let name = node["HostName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| dns.split('.').next().unwrap_or_default());
    Peer {
        name: name.into(),
        dns: dns.into(),
        os: node["OS"].as_str().unwrap_or_default().into(),
        online: node["Online"].as_bool(),
    }
}

impl Network {
    fn inactive(status: Status) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }
    pub(crate) fn parse(data: &V) -> Self {
        match data["BackendState"].as_str() {
            Some("NeedsLogin" | "NeedsMachineAuth") => return Self::inactive(Status::Login),
            Some("Stopped" | "Starting" | "NoState") => return Self::inactive(Status::Stopped),
            Some("Running") => {}
            _ => return Self::inactive(Status::Error),
        }
        let Some(ip) = address(&data["Self"]).or_else(|| address(data)) else {
            return Self::inactive(Status::Error);
        };
        let peers = data["Peer"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values())
            .filter_map(|v| {
                let addr = address(v)?;
                (addr != ip).then(|| (addr, peer(v)))
            })
            .collect();
        Self {
            status: Status::Running,
            ip: Some(ip),
            name: peer(&data["Self"]).name,
            peers,
        }
    }
    pub fn resolve(&self, input: &str) -> Result<Ipv4Addr> {
        let input = input.trim();
        if let Ok(ip) = input.parse::<Ipv4Addr>() {
            if !wire::shared_range(ip) {
                ensure!(
                    wire::lan((ip, PORT).into()),
                    "仅支持局域网或 Tailscale 私有网络地址"
                );
                return Ok(ip);
            }
        }
        ensure!(
            self.status == Status::Running,
            "请先连接 Tailscale，再尝试远程连接"
        );
        let key = input.trim_end_matches('.');
        ensure!(!key.is_empty(), "请输入设备名称或 IP");
        let ip = if let Ok(ip) = input.parse::<Ipv4Addr>() {
            ip
        } else {
            ensure!(!input.contains(':'), "仅支持局域网或 Tailscale IPv4");
            let mut matches = self.peers.iter().filter(|(_, p)| {
                [
                    p.name.as_str(),
                    &p.dns,
                    p.dns.split('.').next().unwrap_or_default(),
                ]
                .iter()
                .any(|s| s.eq_ignore_ascii_case(key))
            });
            let (&ip, _) = matches
                .next()
                .context("未找到设备，请确认两台电脑已加入同一个 Tailscale 私有网络")?;
            ensure!(
                matches.next().is_none(),
                "存在同名设备，请在「私有网络」中按 IP 选择"
            );
            ip
        };
        let p = self
            .peers
            .get(&ip)
            .context("未找到设备，请确认两台电脑已加入同一个 Tailscale 私有网络")?;
        ensure!(
            p.online != Some(false),
            "目标设备当前离线，请检查对方的网络连接"
        );
        Ok(ip)
    }
}

fn executable() -> Option<PathBuf> {
    #[cfg(windows)]
    let known = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join(r"Tailscale\tailscale.exe"));
    #[cfg(not(windows))]
    let known = [
        "/usr/local/bin/tailscale",
        "/opt/homebrew/bin/tailscale",
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        "/usr/bin/tailscale",
    ]
    .into_iter()
    .map(PathBuf::from);
    let paths = std::env::var_os("PATH").unwrap_or_default();
    known
        .chain(std::env::split_paths(&paths).map(|p| {
            p.join(if cfg!(windows) {
                "tailscale.exe"
            } else {
                "tailscale"
            })
        }))
        .find(|p| p.is_absolute() && p.is_file())
}

pub(crate) async fn detect() -> Network {
    let Some(path) = executable() else {
        return Network::inactive(Status::Missing);
    };
    let mut cmd = tokio::process::Command::new(path);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    #[cfg(target_os = "macos")]
    cmd.env("TAILSCALE_BE_CLI", "1");
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        cmd.kill_on_drop(true).args(["status", "--json"]).output(),
    )
    .await;
    if let Ok(Ok(out)) = result {
        if let Ok(data) = serde_json::from_slice::<V>(&out.stdout) {
            let net = Network::parse(&data);
            if out.status.success() || net.status != Status::Running {
                return net;
            }
        }
    }
    Network::inactive(Status::Error)
}

pub async fn monitor(state: Arc<Mutex<agent::State>>) {
    let wake = state.lock().unwrap().tail_refresh.clone();
    loop {
        let net = detect().await;
        let delay = {
            let mut st = state.lock().unwrap();
            if st.tail.status != net.status {
                diagnostics::tailscale(net.status);
            }
            if st.tail != net {
                st.revision += 1;
                st.tail = net;
            }
            if st.cfg.tailscale_sharing {
                5
            } else {
                30
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(delay), wake.notified()).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_and_names() {
        for (ip, expected) in [
            ("100.63.255.255", false),
            ("100.64.0.0", true),
            ("100.127.255.255", true),
            ("100.128.0.0", false),
        ] {
            assert_eq!(wire::shared_range(ip.parse().unwrap()), expected)
        }
        let mut net = Network::parse(
            &json!({"BackendState":"Running","TailscaleIPs":["100.64.1.1"],"Peer":{
                "a":{"HostName":"Studio","DNSName":"mac.test.ts.net.","TailscaleIPs":["::1","100.64.1.2"],"Online":true},
                "b":{"TailscaleIPs":["100.64.1.3"],"Online":false},
                "c":{"TailscaleIPs":["8.8.8.8"]}
            }}),
        );
        assert_eq!(net.peers.len(), 2);
        for key in ["studio", "MAC", "mac.test.ts.net.", "100.64.1.2"] {
            assert_eq!(net.resolve(key).unwrap().to_string(), "100.64.1.2")
        }
        for key in [
            "100.64.1.1",
            "100.64.1.3",
            "100.64.1.4",
            "8.8.8.8",
            "unknown",
        ] {
            assert!(net.resolve(key).is_err())
        }
        net.peers.insert(
            "100.64.1.4".parse().unwrap(),
            Peer {
                name: "studio".into(),
                ..Default::default()
            },
        );
        assert!(net.resolve("studio").is_err());
        assert_eq!(
            Network::parse(&json!({"BackendState":"NeedsLogin"})).status,
            Status::Login
        );
        assert_eq!(
            Network::parse(&json!({"BackendState":"Running"})).status,
            Status::Error
        );
    }
    #[tokio::test]
    #[ignore = "requires a running Tailscale client"]
    async fn installed_client() {
        let net = detect().await;
        assert_eq!(net.status, Status::Running);
        assert!(net.ip.is_some());
        println!("Peers: {}", net.peers.len());
        // Exercise the wildcard listener against this machine only.
        let ip = net.ip.unwrap();
        let server = wire::endpoint(([0, 0, 0, 0], 0).into()).unwrap();
        let client = wire::endpoint(([0, 0, 0, 0], 0).into()).unwrap();
        let connecting = client
            .connect(
                (ip, server.local_addr().unwrap().port()).into(),
                "localhost",
            )
            .unwrap();
        let request = tokio::time::timeout(Duration::from_secs(5), server.accept())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(request.local_ip(), Some(ip.into()));
        let (c, s) = tokio::join!(connecting, async { request.await });
        let _client = c.unwrap();
        assert_eq!(s.unwrap().local_ip(), Some(ip.into()));
    }
}
