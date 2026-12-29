//! Private, turn-scoped Playwright worker. Never accept process options from the peer.
use super::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub persistent: bool,
    pub hidden: bool,
    pub channel: String,
}
fn paths() -> Option<(PathBuf, PathBuf)> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let node = if cfg!(windows) { "node.exe" } else { "node" };
    let script = "driver/src/index.mjs";
    let mut pair = (
        dir.join(node),
        dir.join(if cfg!(windows) { "." } else { "../Resources" })
            .join(script),
    );
    if cfg!(debug_assertions) && !pair.0.exists() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/browser");
        pair = (base.join(node), base.join(script));
    }
    (pair.0.is_file() && pair.1.is_file()).then_some(pair)
}
fn profile() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("用户目录不可用")?
        .join("NetPilot/BrowserProfile"))
}
pub fn clear_profile() -> Result<()> {
    let path = profile()?;
    if path.exists() {
        std::fs::remove_dir_all(path)?
    }
    Ok(())
}
pub fn available() -> Vec<&'static str> {
    if paths().is_none() {
        return vec![];
    }
    let mut channels = vec![];
    if cfg!(windows) {
        for (channel, name) in [
            ("msedge", "Microsoft/Edge/Application/msedge.exe"),
            ("chrome", "Google/Chrome/Application/chrome.exe"),
        ] {
            if ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
                .iter()
                .filter_map(std::env::var_os)
                .any(|d| PathBuf::from(d).join(name).is_file())
            {
                channels.push(channel)
            }
        }
    } else {
        for (channel, name) in [("chrome", "Google Chrome"), ("msedge", "Microsoft Edge")] {
            if Path::new(&format!("/Applications/{name}.app/Contents/MacOS/{name}")).is_file() {
                channels.push(channel)
            }
        }
    }
    channels
}
impl Settings {
    pub fn selected(&self) -> Option<&'static str> {
        available()
            .into_iter()
            .find(|c| self.channel.is_empty() || *c == self.channel)
    }
}
// name, arguments, description. Read-only entries precede all writes.
const READ: &[(&str, &str, &str)] = &[
    ("tabs", "", "List dedicated browser tabs"),
    (
        "inspect",
        "query? role? offset?",
        "Page elements. One-use snapshot, 30 seconds.",
    ),
    (
        "find",
        "query role? offset?",
        "Find visible elements by label substring",
    ),
    (
        "wait",
        "query role?",
        "Wait briefly for a visible matching element",
    ),
    ("extract", "", "Read page text and table cells"),
    ("screenshot", "", "Capture current viewport"),
];
const WRITE: &[(&str, &str, &str)] = &[
    ("open", "url", "Open HTTP(S) URL in a new dedicated tab"),
    ("select_tab", "tab", "Select tab by id"),
    ("close", "", "Close selected tab"),
    ("back", "", "Go back in selected tab"),
    (
        "click",
        "snapshot id expect?",
        "Click once. expect is newly visible exact success text",
    ),
    (
        "press",
        "snapshot id key expect?",
        "Enter, Tab, Escape, ArrowDown, ArrowUp or Space",
    ),
    ("fill", "snapshot id text", "Replace plain text"),
    ("select", "snapshot id value", "Select option by value"),
    (
        "check",
        "snapshot id checked",
        "Set checkbox to true or false (string)",
    ),
    (
        "scroll",
        "snapshot id direction",
        "Scroll up or down at element",
    ),
    (
        "upload",
        "snapshot id path origin",
        "Attach one absolute host file. Supply element origin",
    ),
    (
        "download",
        "snapshot id path origin",
        "Click to download to new absolute path. Supply element origin",
    ),
];
fn file(name: &str) -> bool {
    matches!(name, "upload" | "download")
}
pub(super) fn tools(read: bool, files: bool) -> Vec<V> {
    READ.iter().chain(WRITE.iter().filter(|(name,_,_)|!read&&(!file(name)||files))).map(|(name,args,desc)|{
 let mut props=json!({});let mut required=vec![];
 for arg in args.split_whitespace(){
 let key=arg.trim_end_matches('?');
 props[key]=json!({"type":if key=="offset"{"integer"}else{"string"}});
 if key==arg{required.push(key)}
 }
 json!({"type":"function","name":format!("browser_{name}"),"description":desc,"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}})
 }).collect()
}
pub(crate) fn authorize(q: &V, g: &agent::Grant) -> Result<bool> {
    let name = s(q, "op").strip_prefix("browser_").context("未知操作")?;
    let write = WRITE.iter().any(|t| t.0 == name);
    ensure!(
        g.ai && g.browser && (!write || g.write) && (!file(name) || g.files),
        "未授权浏览器操作"
    );
    let spec = tools(!g.write, g.files)
        .into_iter()
        .find(|v| v["name"] == q["op"])
        .context("未知浏览器操作")?;
    let schema = &spec["inputSchema"];
    for (key, value) in q.as_object().context("请求格式错误")? {
        if matches!(key.as_str(), "assistant" | "op") {
            continue;
        }
        let kind = &schema["properties"][key]["type"];
        ensure!(
            (kind == "integer" && value.is_u64())
                || (kind == "string" && value.as_str().is_some_and(|v| v.len() <= 4096)),
            "浏览器参数错误"
        )
    }
    ensure!(
        schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| q.get(k.as_str().unwrap()).is_some()),
        "缺少浏览器参数"
    );
    Ok(write && (!g.unattended_write || file(name)))
}
pub(crate) struct Runtime {
    child: Option<tokio::process::Child>,
    input: ChildStdin,
    output: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    seq: u64,
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            tokio::spawn(async move {
                if tokio::time::timeout(Duration::from_secs(3), child.wait())
                    .await
                    .is_err()
                {
                    let _ = child.kill().await;
                }
            });
        }
    }
}
impl Runtime {
    pub(crate) async fn start(cfg: &Settings) -> Result<Self> {
        let channel = cfg.selected().context("请安装 Chrome 或 Edge")?;
        let (node, script) = paths().context("缺少浏览器驱动")?;
        let mut cmd = Command::new(node);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd
            .arg(script)
            .env_remove("NODE_OPTIONS")
            .env_remove("NODE_PATH")
            .env_remove("DEBUG")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let mut rt = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()).lines(),
            child: Some(child),
            seq: 0,
        };
        let path = if cfg.persistent {
            Some(profile()?)
        } else {
            None
        };
        rt.call(
            "start",
            json!({"channel":channel,"profile":path,"headless":cfg.hidden}),
        )
        .await?;
        Ok(rt)
    }
    async fn call(&mut self, method: &str, params: V) -> Result<V> {
        self.seq += 1;
        tokio::time::timeout(Duration::from_secs(18), async {
            write(
                &mut self.input,
                json!({"jsonrpc":"2.0","id":self.seq,"method":method,"params":params}),
            )
            .await?;
            let mut msg: V =
                serde_json::from_str(&self.output.next_line().await?.context("浏览器驱动已退出")?)?;
            ensure!(msg["id"] == self.seq, "浏览器会话失效");
            if !msg["error"].is_null() {
                bail!(
                    "{}",
                    match s(&msg["error"], "message") {
                        "denied" => "浏览器拒绝操作",
                        "stale" => "浏览器目标已失效，请重新读取",
                        "unknown" => "浏览器超时，请核验结果，勿重复操作",
                        _ => "浏览器操作失败，请检查页面及浏览器策略，勿重复操作",
                    }
                )
            }
            Ok(msg["result"].take())
        })
        .await
        .context("浏览器超时，请核验结果")?
    }
    pub(crate) async fn preview(&mut self, q: &V) -> Result<String> {
        let mut q = q.clone();
        q.as_object_mut().unwrap().remove("assistant");
        let target = self.call("preview", q.clone()).await?;
        let title = format!("允许 AI 操作独立浏览器？\n{target}\n{q}");
        ensure!(
            title.chars().count() <= 800,
            "请缩短浏览器请求以完整显示授权内容"
        );
        Ok(title)
    }
    pub(crate) async fn run(&mut self, q: &V) -> Result<(V, Vec<u8>)> {
        let mut v = self.call("run", q.clone()).await?;
        let data = if let Some(img) = v.as_object_mut().and_then(|m| m.remove("image")) {
            B64.decode(img.as_str().context("图片错误")?)?
        } else {
            vec![]
        };
        Ok((v, data))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_policy() {
        let mut g = agent::Grant {
            ai: true,
            browser: true,
            ..Default::default()
        };
        let mut q = json!({"op":"browser_download","snapshot":"s","id":"1","path":"/out","origin":"https://a"});
        assert!(authorize(&q, &g).is_err());
        g.write = true;
        g.unattended_write = true;
        assert!(authorize(&q, &g).is_err());
        g.files = true;
        assert!(authorize(&q, &g).unwrap());
        q["extra"] = json!(true);
        assert!(authorize(&q, &g).is_err());
        assert!(authorize(&json!({"op":"browser_eval"}), &g).is_err());
    }
}
