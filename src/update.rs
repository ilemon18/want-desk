// GitHub is the trust root. Only release builds from an explicitly bound
// repository can download packages. No remote strings are evaluated as code.
use ring::digest::{digest, SHA256};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
};
use wantdesk::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: Option<&str> = match option_env!("WANTDESK_REPOSITORY") {
    Some(repo) => Some(repo),
    None => option_env!("NETPILOT_REPOSITORY"),
};
const PLATFORM: &str = if cfg!(windows) { "win" } else { "macos" };
#[derive(Clone, Debug)]
struct Package {
    version: String,
    url: String,
    size: usize,
    sha: String,
}
fn version(s: &str) -> Result<[u16; 3]> {
    let parts = s
        .split('.')
        .map(str::parse::<u16>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        parts.len() == 3 && format!("{}.{}.{}", parts[0], parts[1], parts[2]) == s,
        "版本格式错误"
    );
    Ok([parts[0], parts[1], parts[2]])
}
fn repository() -> Result<&'static str> {
    let r = REPO.context("本地构建未绑定 GitHub 仓库")?;
    ensure!(
        r.split('/').count() == 2
            && r.split('/').all(|p| !p.is_empty()
                && p != "."
                && p != ".."
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
        "仓库地址无效"
    );
    Ok(r)
}
fn parse(repo: &str, data: &[u8]) -> Result<Option<Package>> {
    let v: V = serde_json::from_slice(data)?;
    let ver = v["version"].as_str().context("缺少版本")?;
    // Legacy releases have higher version numbers and no product marker.
    if version(ver)? <= version(VERSION)? || v["product"] != "WantDesk" {
        return Ok(None);
    }
    // Released 0.1.x clients require platforms.macos to point to a ZIP.
    let assets = &v["platforms"];
    let p = if cfg!(target_os = "macos") {
        assets.get("macos_dmg").unwrap_or(&assets[PLATFORM])
    } else {
        &assets[PLATFORM]
    };
    let ext = if cfg!(windows) { "exe" } else { "dmg" };
    let url = format!(
        "https://github.com/{repo}/releases/download/v{ver}/wantdesk-{PLATFORM}-{ver}.{ext}"
    );
    ensure!(p["url"] == url, "安装包来源不匹配");
    let size = p["size"].as_u64().context("缺少大小")? as usize;
    let sha = p["sha256"].as_str().context("缺少校验值")?;
    ensure!(
        (1..=512 << 20).contains(&size)
            && sha.len() == 64
            && sha.bytes().all(|b| b.is_ascii_hexdigit()),
        "安装包信息无效"
    );
    Ok(Some(Package {
        version: ver.into(),
        url,
        size,
        sha: sha.to_ascii_lowercase(),
    }))
}
fn fetch(url: &str, max: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    use std::process::Stdio;
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(r"C:\Windows\System32\curl.exe");
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    let mut child = cmd
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "12",
            "--max-time",
            "180",
            "--max-redirs",
            "5",
            "--max-filesize",
            &max.to_string(),
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut buf = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(max as u64 + 1)
        .read_to_end(&mut buf);
    let status = child.wait()?;
    read?;
    match status.code() {
        Some(22) => bail!("GitHub 更新资源不可访问，请确认仓库和 Release 可公开下载"),
        Some(28) => bail!("检查或下载更新超时，请稍后重试"),
        Some(63) => bail!("下载内容超过大小限制"),
        _ => {}
    }
    ensure!(
        status.success() && buf.len() <= max,
        "下载失败，请检查网络或 GitHub 发布状态"
    );
    Ok(buf)
}
fn verify(p: &Package, b: &[u8]) -> Result<()> {
    let hash: String = digest(&SHA256, b)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(b.len() == p.size && hash == p.sha, "安装包校验失败");
    Ok(())
}
fn download(p: Package) -> Result<Phase> {
    let dir = dirs::cache_dir()
        .context("缓存目录不可用")?
        .join("NetPilot")
        .join("updates");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(p.url.rsplit('/').next().unwrap());
    if verify_file(&p, &path).is_ok() {
        return Ok(Phase::Ready(p, path));
    }
    let bytes = fetch(&p.url, p.size)?;
    verify(&p, &bytes)?;
    let tmp = path.with_extension("part");
    let result = (|| -> Result<()> {
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result?;
    Ok(Phase::Ready(p, path))
}
fn verify_file(p: &Package, path: &Path) -> Result<()> {
    let metadata = std::fs::symlink_metadata(path).context("更新缓存不可用，请重新下载")?;
    ensure!(
        metadata.is_file() && metadata.len() == p.size as u64,
        "更新缓存大小不匹配，请重新下载"
    );
    verify(p, &std::fs::read(path)?)
}
fn install(p: &Package, path: &Path) -> Result<()> {
    verify_file(p, path)?;
    #[cfg(windows)]
    {
        Command::new(path)
            .args(["/NORESTART", "/CLOSEAPPLICATIONS"])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe()?;
        let app = exe.ancestors().nth(3).context("找不到应用")?;
        ensure!(
            (app.ends_with("WantDesk.app")
                || app.ends_with("Desk-On-LAN.app")
                || app.ends_with("NetPilot.app"))
                && !app.starts_with("/Volumes"),
            "请将 WantDesk.app 放到可写的应用程序目录"
        );
        let stage = app
            .parent()
            .unwrap()
            .join(format!(".wantdesk-{}", std::process::id()));
        std::fs::create_dir(&stage).context("无法写入应用所在目录")?;
        let result = (|| -> Result<()> {
            ensure!(
                Command::new("/bin/sh")
                    .args(["-c", include_str!("copy-dmg.sh"), "wantdesk"])
                    .arg(path)
                    .arg(&stage)
                    .status()?
                    .success(),
                "无法挂载、复制或卸载更新映像"
            );
            let new = stage.join("WantDesk.app");
            ensure!(
                Command::new("/usr/bin/codesign")
                    .args(["--verify", "--deep", "--strict"])
                    .arg(&new)
                    .status()?
                    .success(),
                "应用签名损坏"
            );
            let info = new.join("Contents/Info.plist");
            for (key, expected) in [
                ("CFBundleIdentifier", "io.netpilot.desktop"),
                ("CFBundleShortVersionString", p.version.as_str()),
            ] {
                let o = Command::new("/usr/libexec/PlistBuddy")
                    .args(["-c", &format!("Print :{key}")])
                    .arg(&info)
                    .output()?;
                ensure!(
                    o.status.success() && String::from_utf8(o.stdout)?.trim() == expected,
                    "安装包版本或标识不匹配"
                );
            }
            Command::new("/bin/sh")
                .args([
                    "-c",
                    include_str!("replace.sh"),
                    "wantdesk",
                    &std::process::id().to_string(),
                ])
                .arg(app)
                .arg(&stage)
                .spawn()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(stage);
        }
        result?;
    }
    Ok(())
}
enum Phase {
    Idle,
    Busy(&'static str),
    Current,
    Found(Package),
    Ready(Package, PathBuf),
    Failed(String),
}
pub struct Updates {
    phase: Phase,
    rx: Option<mpsc::Receiver<Result<Phase>>>,
    next_check: Option<Instant>,
}
impl Default for Updates {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            rx: None,
            next_check: None,
        }
    }
}
impl Updates {
    fn start(&mut self, label: &'static str, job: impl FnOnce() -> Result<Phase> + Send + 'static) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.phase = Phase::Busy(label);
        std::thread::spawn(move || {
            let result = job();
            if let Err(e) = &result {
                diagnostics::failure("update", e);
            }
            let _ = tx.send(result);
        });
    }
    fn check(&mut self) {
        self.start("正在检查更新…", || {
            let repo = repository()?;
            let data = fetch(
                &format!("https://github.com/{repo}/releases/latest/download/latest.json"),
                256 << 10,
            )?;
            Ok(parse(repo, &data)?.map_or(Phase::Current, Phase::Found))
        })
    }
    fn download(&mut self, p: Package) {
        self.start("正在下载并校验…", move || download(p))
    }
    pub fn tick(&mut self, enabled: bool) {
        let auto = enabled && !cfg!(debug_assertions) && repository().is_ok();
        self.advance(auto, Instant::now());
    }
    fn advance(&mut self, auto: bool, now: Instant) {
        if !auto {
            self.next_check = None;
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.rx = None;
                    self.phase = r.unwrap_or_else(|e| Phase::Failed(e.to_string()));
                    if auto {
                        let seconds = if matches!(self.phase, Phase::Failed(_)) {
                            900
                        } else {
                            6 * 3600
                        };
                        self.next_check = Some(now + Duration::from_secs(seconds));
                        if let Phase::Found(p) = &self.phase {
                            self.download(p.clone())
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.phase = Phase::Failed("更新任务中断".into());
                    if auto {
                        self.next_check = Some(now + Duration::from_secs(900));
                    }
                }
                _ => {}
            }
        }
        if auto
            && self.rx.is_none()
            && self.next_check.is_none_or(|due| now >= due)
            && !matches!(self.phase, Phase::Ready(..))
        {
            self.check()
        }
    }
    pub fn status(&self) -> V {
        let (message, action) = match &self.phase {
            Phase::Idle => (format!("WantDesk v{VERSION}"), "check"),
            Phase::Current => ("已是最新版本".into(), "check"),
            Phase::Failed(e) => (e.clone(), "check"),
            Phase::Busy(label) => (label.to_string(), ""),
            Phase::Found(p) | Phase::Ready(p, _) => (
                format!("新版本 v{}", p.version),
                if matches!(self.phase, Phase::Ready(..)) {
                    "install"
                } else {
                    "download"
                },
            ),
        };
        json!({"message":message,"action":action,"bound":repository().is_ok(),"auto":!cfg!(debug_assertions)})
    }
    pub fn apply(&mut self, action: &str, active: bool) -> Result<bool> {
        repository()?;
        self.apply_bound(action, active)
    }
    fn apply_bound(&mut self, action: &str, active: bool) -> Result<bool> {
        match (action, &self.phase) {
            ("check", _) => self.check(),
            ("download", Phase::Found(p)) => self.download(p.clone()),
            ("install", Phase::Ready(p, path)) => {
                ensure!(!active, "请先断开所有会话再安装");
                if let Err(e) = install(p, path) {
                    diagnostics::failure("update.install", &e);
                    self.phase = Phase::Failed(e.to_string());
                    self.next_check = Some(Instant::now() + Duration::from_secs(900));
                    return Err(e);
                }
                return Ok(true);
            }
            _ => bail!("更新状态已变化"),
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> V {
        let ext = if cfg!(windows) { "exe" } else { "dmg" };
        let mut v = json!({"product":"WantDesk","version":"65535.0.1","platforms":{}});
        v["platforms"][PLATFORM] = json!({
            "url":format!("https://github.com/o/r/releases/download/v65535.0.1/wantdesk-{PLATFORM}-65535.0.1.{ext}"),
            "size":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        });
        v
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn prefer_dmg_with_legacy_zip() {
        let mut v = fixture();
        v["platforms"]["macos_dmg"] = v["platforms"]["macos"].clone();
        v["platforms"]["macos"]["url"] = json!(
            "https://github.com/o/r/releases/download/v65535.0.1/wantdesk-macos-65535.0.1.zip"
        );
        assert!(parse("o/r", v.to_string().as_bytes())
            .unwrap()
            .unwrap()
            .url
            .ends_with(".dmg"));
        v["platforms"]["macos_dmg"]["url"] = json!("https://example.org/other.dmg");
        assert!(parse("o/r", v.to_string().as_bytes()).is_err());
    }
    #[test]
    fn cache_loss_allows_rechecking_but_active_sessions_keep_ready() {
        let package = parse("o/r", fixture().to_string().as_bytes())
            .unwrap()
            .unwrap();
        let mut updates = Updates {
            phase: Phase::Ready(package, PathBuf::new()),
            ..Default::default()
        };
        assert!(updates.apply_bound("install", true).is_err());
        assert_eq!(updates.status()["message"], "新版本 v65535.0.1");
        assert_eq!(updates.status()["action"], "install");
        assert!(updates.apply_bound("install", false).is_err());
        assert_eq!(updates.status()["action"], "check");
    }
    #[test]
    fn scheduled_checks_back_off_and_respect_disable() {
        for (result, delay) in [
            (Ok(Phase::Current), 21600),
            (Err(anyhow::anyhow!("offline")), 900),
        ] {
            let (tx, rx) = mpsc::channel();
            tx.send(result).unwrap();
            let mut updates = Updates {
                rx: Some(rx),
                ..Default::default()
            };
            let now = Instant::now();
            updates.advance(true, now);
            assert_eq!(updates.next_check, Some(now + Duration::from_secs(delay)));
            updates.advance(true, now + Duration::from_secs(delay - 1));
            assert!(updates.rx.is_none());
            updates.advance(false, now + Duration::from_secs(delay));
            assert!(updates.next_check.is_none() && updates.rx.is_none());
        }
    }
    #[test]
    fn ignore_legacy_release_after_version_reset() {
        let legacy = br#"{"version":"0.1.2","platforms":{}}"#;
        assert!(parse("o/r", legacy).unwrap().is_none());
        let mut other = fixture();
        other["product"] = json!("Other");
        assert!(parse("o/r", other.to_string().as_bytes())
            .unwrap()
            .is_none());
    }
    #[test]
    fn only_bound_asset_and_exact_bytes() {
        let v = fixture().to_string();
        assert!(parse("another/r", v.as_bytes()).is_err());
        let p = parse("o/r", v.as_bytes()).unwrap().unwrap();
        assert!(verify(&p, b"abc").is_ok());
        assert!(verify(&p, b"xyz").is_err());
        assert!(verify(&p, b"abc!").is_err());
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn reject_legacy_zip() {
        let data = fixture().to_string().replace(".dmg", ".zip");
        assert!(parse("o/r", data.as_bytes()).is_err());
    }
    #[test]
    fn stable_versions_and_limits() {
        assert!(version("1.10.0").unwrap() > version("1.9.9").unwrap());
        for bad in ["01.2.3", "v1.2.3", "1.0", "1.2.3-beta", "1.2.3/.."] {
            assert!(version(bad).is_err())
        }
        let mut v = fixture();
        v["platforms"][PLATFORM]["size"] = json!(0);
        assert!(parse("o/r", v.to_string().as_bytes()).is_err());
        v["version"] = json!(VERSION);
        assert!(parse("o/r", v.to_string().as_bytes()).unwrap().is_none());
    }
}
