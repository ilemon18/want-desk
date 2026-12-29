//! Built-in tools only. Never expose command execution through external MCP.
use crate::{platform::s, *};
use std::process::Stdio;
use tokio::io::AsyncReadExt;

pub fn tools(os: &str, read: bool, cua: bool) -> Vec<V> {
    let mut result = vec![];
    if !matches!(os, "windows" | "macos") {
        return result;
    }
    let mut add = |name: &str, desc: &str, args: &str| {
        let mut props = json!({});
        let mut required = vec![];
        for arg in args.split_whitespace() {
            let key = arg.trim_end_matches('?');
            if arg == key {
                required.push(key)
            }
            props[key] = json!({"type":if key=="offset" {"integer"}else{"string"}});
        }
        result.push(json!({"name":name,"description":desc,"type":"function","inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false}}));
    };
    add(
        "inspect_ui",
        "Foreground [id,role,name], 24 per page. Optional name substring.",
        "query? offset?",
    );
    add("windows", "Visible window titles.", "");
    add(
        "diagnose",
        "Host approval. topic: system, processes, disks, network or overview (first three).",
        "topic",
    );
    if cua {
        add(
            "cua_windows",
            "List visible Cua windows, optionally by application. Use returned window handle.",
            "app?",
        );
        add("cua_inspect","Read one Cua window by handle. Optional name filter. Returns snapshot and [id,role,name].","window query? offset?");
        if !read {
            add("cua_act","Use cua_inspect snapshot and id once to click or set a text field. Reinspect to verify.","snapshot id text?");
        }
    }
    if !read {
        add(
            "act_ui",
            "Use snapshot and id once. Click, or replace field with text. Optional query checks new UI.",
            "snapshot id text? query?",
        );
        add("file_text","Host approval. Absolute path. List directory or read UTF-8. With text create new file.","path text?");
        add(
            "run_command",
            if os == "windows" {
                "Host approval. Windows PowerShell, 500 chars, 8s."
            } else {
                "Host approval. macOS /bin/sh, 500 chars, 8s."
            },
            "command",
        );
    }
    result
}

#[derive(Default)]
pub struct Snapshot {
    current: Option<(String, Instant, Vec<V>)>,
}
pub fn clip(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.into();
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1
    }
    format!("{}…[truncated]", &text[..end])
}
impl Snapshot {
    pub fn page(&mut self, q: &V, tree: V) -> Result<V> {
        let query = s(q, "query").to_lowercase();
        let offset = q["offset"].as_u64().unwrap_or(0) as usize;
        let token = B64.encode(&random()?[..9]);
        let mut rows = vec![];
        let mut elements = vec![];
        let mut next = V::Null;
        for item in tree
            .as_array()
            .context("UI")?
            .iter()
            .filter(|v| s(v, "name").to_lowercase().contains(&query))
            .filter(|v| {
                s(q, "role").is_empty()
                    || s(v, "role").trim_start_matches("ControlType.")
                        == s(q, "role").trim_start_matches("ControlType.")
            })
            .filter(|v| {
                s(q, "state").is_empty()
                    || matches!(s(q, "state"), "enabled" | "focused" | "selected")
                        && v["info"][s(q, "state")] == true
            })
            .filter(|v| {
                s(q, "parent").is_empty() || s(&v["info"], "parent").contains(s(q, "parent"))
            })
            .skip(offset)
        {
            if rows.len() == 24 {
                next = json!(offset + 24);
                break;
            }
            rows.push(json!([
                rows.len().to_string(),
                s(item, "role").trim_start_matches("ControlType."),
                clip(s(item, "name"), 96)
            ]));
            if let Some(info) = item["info"].as_object() {
                if !info.is_empty() {
                    rows.last_mut()
                        .unwrap()
                        .as_array_mut()
                        .unwrap()
                        .push(item["info"].clone());
                }
            }
            elements.push(item.clone());
        }
        self.current = Some((token.clone(), Instant::now(), elements));
        Ok(json!({"snapshot":token,"rows":rows,"nextOffset":next}))
    }
    pub fn resolve(&mut self, q: &V) -> Result<V> {
        let (token, time, items) = self.current.take().context("请重新读取界面")?;
        ensure!(
            token == s(q, "snapshot") && time.elapsed() < Duration::from_secs(30),
            "请重新读取界面"
        );
        let item = items
            .get(s(q, "id").parse::<usize>()?)
            .context("控件已失效")?;
        ensure!(item.to_string().len() < 2048);
        Ok(item.clone())
    }
}

pub fn approval(q: &V, write: bool, files: bool) -> Result<String> {
    let detail = match s(q, "op") {
        "diagnose" => {
            let topic = s(q, "topic");
            ensure!(matches!(
                topic,
                "system" | "processes" | "disks" | "network" | "overview"
            ));
            format!("读取系统诊断 {topic}")
        }
        "run_command" => {
            let command = s(q, "command");
            ensure!(
                write && !command.is_empty() && command.chars().count() <= 500,
                "需要 AI 写入权限，命令限 500 字"
            );
            ensure!(!command.chars().any(|c| c.is_control() && c != '\n'
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')));
            format!("以当前用户执行任意命令，可读写文件或更改系统，停止后副作用可能保留\n{command}")
        }
        "file_text" => {
            ensure!(files && write, "需要文件传输和 AI 写入权限");
            let path = s(q, "path");
            ensure!(std::path::Path::new(path).is_absolute() && path.len() <= 512);
            if let Some(text) = q.get("text") {
                ensure!(text.is_string() && s(q, "text").len() <= 2048);
                format!("新建文件 {path:?}\n{text}")
            } else {
                format!("读取文件或列出目录 {path:?}")
            }
        }
        _ => bail!("未知操作"),
    };
    Ok(format!("允许 AI 本次操作并将结果发送给模型？\n{detail}"))
}

async fn file(q: &V) -> Result<V> {
    use tokio::fs;
    let path = s(q, "path");
    if let Some(text) = q["text"].as_str() {
        use tokio::io::AsyncWriteExt;
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .await?;
        f.write_all(text.as_bytes()).await?;
        f.flush().await?;
        return Ok(json!({"created":true}));
    }
    let meta = fs::metadata(path).await?;
    if meta.is_dir() {
        let mut dir = fs::read_dir(path).await?;
        let mut names = vec![];
        while let Some(entry) = dir.next_entry().await? {
            if names.len() == 32 {
                return Ok(json!({"names":names,"more":true}));
            }
            names.push(clip(&entry.file_name().to_string_lossy(), 96));
        }
        return Ok(json!({"names":names}));
    }
    ensure!(meta.is_file());
    let mut data = vec![];
    fs::File::open(path)
        .await?
        .take(3073)
        .read_to_end(&mut data)
        .await?;
    Ok(json!({"text":clip(&String::from_utf8_lossy(&data),3072)}))
}

fn script(q: &V) -> Result<String> {
    if q["op"] == "diagnose" && q["topic"] == "overview" {
        return Ok(["system", "processes", "disks"]
            .iter()
            .map(|topic| script(&json!({"op":"diagnose","topic":topic})))
            .collect::<Result<Vec<_>>>()?
            .join("\n"));
    }
    let code=match s(q,"topic"){
        _ if q["op"]=="run_command"=>s(q,"command"),
        #[cfg(windows)]
        "system"=>"Get-CimInstance Win32_OperatingSystem | Select Caption,LastBootUpTime,TotalVisibleMemorySize,FreePhysicalMemory | ConvertTo-Json -Compress",
        #[cfg(windows)]
        "disks"=>"Get-PSDrive -PSProvider FileSystem | Select Name,Used,Free | ConvertTo-Json -Compress",
        #[cfg(windows)]
        "processes"=>"Get-Process | Sort WorkingSet64 -Descending | Select -First 10 Id,Name,WorkingSet64,CPU | ConvertTo-Json -Compress",
        #[cfg(windows)]
        "network"=>"Get-NetIPConfiguration | Select InterfaceAlias,@{n='IPv4';e={$_.IPv4Address.IPAddress}} | ConvertTo-Json -Compress",
        #[cfg(not(windows))]
        "system"=>"sw_vers; uptime; sysctl hw.memsize; vm_stat",
        #[cfg(not(windows))]
        "disks"=>"df -h / /System/Volumes/Data",
        #[cfg(not(windows))]
        "processes"=>"ps -A -o pid,%cpu,rss,comm -r | head -11",
        #[cfg(not(windows))]
        "network"=>"scutil --nwi",
        _=>bail!("未知诊断")
    };
    Ok(code.to_owned())
}
async fn execute(q: &V) -> Result<V> {
    if q["op"] == "file_text" {
        return file(q).await;
    }
    let code = script(q)?;
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = tokio::process::Command::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        );
        cmd.creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command"]).arg(format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; {code}"));
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = tokio::process::Command::new("/bin/sh");
        cmd.args(["-c", &code])
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        cmd
    };
    let mut child = cmd
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    async fn capture(mut pipe: impl tokio::io::AsyncRead + Unpin, n: usize) -> Result<String> {
        let mut data = vec![];
        (&mut pipe)
            .take(n as u64 + 1)
            .read_to_end(&mut data)
            .await?;
        tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await?;
        Ok(clip(&String::from_utf8_lossy(&data), n))
    }
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (out, err, status) =
        tokio::join!(capture(stdout, 3072), capture(stderr, 768), child.wait());
    Ok(json!({"exit":status?.code(),"out":out?,"err":err?}))
}
pub async fn run(q: &V) -> Result<V> {
    tokio::time::timeout(Duration::from_secs(8), execute(q))
        .await
        .context("操作超时，结果未知，请先核验")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_page() {
        let mut snapshot = Snapshot::default();
        let data: Vec<_> = (0..40)
            .map(|i| json!({"index":i,"name":"Save","role":"ControlType.Button"}))
            .collect();
        let page = snapshot
            .page(&json!({"query":"sav","offset":2}), json!(data))
            .unwrap();
        assert_eq!(page["rows"].as_array().unwrap().len(), 24);
        assert_eq!(page["nextOffset"], 26);
        let q = json!({"id":"1","snapshot":page["snapshot"]});
        assert_eq!(snapshot.resolve(&q).unwrap()["index"], 3);
        assert!(snapshot.resolve(&q).is_err());
        snapshot.page(&json!({}), json!(data)).unwrap();
        assert!(snapshot.resolve(&q).is_err());
        assert_eq!(clip("中文", 4), "中…[truncated]");
    }
    #[test]
    fn scope() {
        assert!(approval(&json!({"op":"diagnose","topic":"echo"}), true, true).is_err());
        assert!(approval(
            &json!({"op":"run_command","command":"echo test"}),
            false,
            true
        )
        .is_err());
        assert!(approval(&json!({"op":"file_text","path":"relative"}), true, true).is_err());
        for topic in ["system", "processes", "disks", "network"] {
            let q = json!({"op":"diagnose","topic":topic,"command":"ignored"});
            assert!(approval(&q, false, false).is_ok());
            assert!(!script(&q).unwrap().contains("ignored"));
        }
    }
    #[tokio::test]
    async fn bounded_output() {
        let code = if cfg!(windows) {
            "'x' * 5000"
        } else {
            "printf '%05000d' 0"
        };
        let out = run(&json!({"op":"run_command","command":code}))
            .await
            .unwrap();
        assert_eq!(out["exit"], 0);
        assert!(s(&out, "out").ends_with("[truncated]"));
    }
}

#[cfg(test)]
#[tokio::test]
async fn file_create_never_replaces_existing_content() -> Result<()> {
    let path = std::env::current_dir()?.join(format!(".wantdesk-test-{}", now()));
    let mut q = json!({"op":"file_text","path":path,"text":"one"});
    assert!(approval(&q, true, false).is_err());
    assert!(approval(&q, true, true).is_ok());
    run(&q).await?;
    q["text"] = json!("two");
    let duplicate = run(&q).await;
    q.as_object_mut().unwrap().remove("text");
    let content = run(&q).await;
    tokio::fs::remove_file(path).await?;
    assert!(duplicate.is_err());
    assert_eq!(content?["text"], "one");
    Ok(())
}
