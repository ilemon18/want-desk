use crate::{
    agent::{Agent, Grant},
    platform::s,
    wire::*,
    *,
};
use std::path::PathBuf;
use tokio::{fs::File, io::AsyncWriteExt, time::timeout};
pub const BLOCK: usize = 262144;
pub const WINDOW: usize = 4 * BLOCK;
pub fn digests(bytes: &[u8]) -> Vec<String> {
    bytes
        .chunks(BLOCK)
        .map(|block| B64.encode(ring::digest::digest(&ring::digest::SHA256, block)))
        .collect()
}

struct Partial {
    transfer: String,
    path: PathBuf,
    file: Option<File>,
    left: u64,
    target: Option<drag::Destination>,
}
impl Drop for Partial {
    fn drop(&mut self) {
        self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}
pub(crate) fn filename(name: &str) -> Result<&str> {
    ensure!(
        !name.is_empty()
            && name.len() <= 180
            && !name.ends_with([' ', '.'])
            && !name.contains(['/', '\\', ':', '?', '*', '"', '<', '>', '|'])
            && !name
                .chars()
                .any(|c| c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')),
        "文件名不受支持"
    );
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    ensure!(
        !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) && !["COM", "LPT"]
            .iter()
            .any(|prefix| base.strip_prefix(prefix).is_some_and(|n| matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            ))),
        "文件名不受支持"
    );
    Ok(name)
}
// Each window has one acknowledgment. Consume one block at a time while QUIC
// receives the rest, and check the end marker before accepting the window.
async fn batch(state: &mut Option<Partial>, q: &V, mut body: quinn::RecvStream) -> Result<()> {
    let part = state.as_mut().context("未接收文件")?;
    let size = part.left.min(WINDOW as u64) as usize;
    let hashes = q["digests"].as_array().context("缺少分块校验")?;
    ensure!(
        size > 0 && hashes.len() == size.div_ceil(BLOCK),
        "文件长度不符"
    );
    let mut buffer = vec![0; BLOCK.min(size)];
    for expected in hashes {
        let len = part.left.min(BLOCK as u64) as usize;
        let data = &mut buffer[..len];
        body.read_exact(data).await?;
        ensure!(
            expected == &B64.encode(ring::digest::digest(&ring::digest::SHA256, data)),
            "分块校验失败"
        );
        part.file
            .as_mut()
            .context("closed")?
            .write_all(data)
            .await?;
        part.left -= len as u64;
    }
    body.read_to_end(0).await?;
    Ok(())
}

async fn receive(
    a: &Agent,
    c: &quinn::Connection,
    state: &mut Option<Partial>,
    q: V,
    refs: &mut drag::References,
) -> Result<()> {
    let transfer = s(&q, "transfer");
    ensure!(!transfer.is_empty() && transfer.len() <= 64, "无效传输编号");
    match s(&q, "action") {
        "offer" => {
            *state = None;
            let name = filename(s(&q, "name"))?;
            let left = q["size"].as_u64().context("size")?;
            ensure!(left <= 8 << 30, "单个文件最多 8 GiB");
            let target = refs.destination(&q, name)?;
            let location = target
                .as_ref()
                .map(|t| t.folder.display().to_string())
                .unwrap_or_else(|| "下载目录 WantDesk".into());
            let title = format!(
                "接收来自 {} 的文件？\n{} · {} 字节\n保存至{location}",
                c.remote_address().ip(),
                name,
                left
            );
            tokio::select! {_=c.closed()=>bail!("已断开"),r=a.ask(title,Grant::default(),false)=>{r?;}}
            #[cfg(test)]
            let folder = PathBuf::from("target").join("transfer-tests");
            #[cfg(not(test))]
            let folder = dirs::download_dir()
                .context("下载目录不可用")?
                .join("WantDesk");
            let folder = if let Some(t) = &target {
                t.check()?;
                t.folder.clone()
            } else {
                tokio::fs::create_dir_all(&folder).await?;
                folder
            };
            let path = folder.join(format!(
                "{:016x}-{}.part",
                u64::from_le_bytes(random()?[..8].try_into()?),
                name
            ));
            let file = File::create_new(&path).await?;
            *state = Some(Partial {
                transfer: transfer.to_owned(),
                path,
                target,
                file: Some(file),
                left,
            });
        }
        "chunk" => {
            let part = state.as_mut().context("未接收文件")?;
            let data = B64.decode(s(&q, "data"))?;
            ensure!(!data.is_empty() && data.len() <= 262144 && data.len() as u64 <= part.left);
            ensure!(
                s(&q, "digest") == B64.encode(ring::digest::digest(&ring::digest::SHA256, &data)),
                "分块校验失败"
            );
            part.file
                .as_mut()
                .context("closed")?
                .write_all(&data)
                .await?;
            part.left -= data.len() as u64;
        }
        "finish" => {
            let mut part = state.take().context("未接收文件")?;
            ensure!(part.left == 0, "文件长度不符");
            let mut file = part.file.take().context("closed")?;
            file.flush().await?;
            file.sync_all().await?;
            drop(file);
            if let Some(t) = &part.target {
                t.commit(&part.path)?;
                refs.received(t);
                return Ok(());
            }
            let dest = part
                .path
                .to_str()
                .context("path")?
                .strip_suffix(".part")
                .context("suffix")?;
            tokio::fs::hard_link(&part.path, dest).await?;
        }
        "cancel" => *state = None,
        _ => bail!("文件操作无效"),
    }
    Ok(())
}
pub type Packet = (quinn::SendStream, V, quinn::RecvStream);
pub async fn consume(
    a: Agent,
    c: quinn::Connection,
    mut rx: tokio::sync::mpsc::Receiver<Packet>,
    screen: Option<drag::Screen>,
) {
    let mut refs = drag::References::new(screen);
    let mut state: Option<Partial> = None;
    loop {
        let item =
            tokio::select! {_=c.closed()=>return,r=timeout(Duration::from_secs(90),rx.recv())=>r};
        let (tx, q, mut body) = match item {
            Ok(Some(x)) => x,
            Ok(None) => return,
            Err(_) => {
                state = None;
                refs.expire();
                continue;
            }
        };
        if let Some(t) = state.as_ref().and_then(|p| p.target.as_ref()) {
            refs.received(t);
        }
        refs.expire();
        if matches!(
            s(&q, "action"),
            "drop_probe" | "drag_probe" | "drag_prepare" | "drag_fetch" | "drag_cancel"
        ) {
            let result = async {
                timeout(Duration::from_secs(5), body.read_to_end(0)).await??;
                refs.handle(&a, &c, &q).await
            }
            .await;
            let (reply, data) = result
                .unwrap_or_else(|_| (json!({"error":"文件不可用、未获批准或拖放已失效"}), vec![]));
            if send(tx, &reply, &data).await.is_err() {
                return;
            }
            continue;
        }
        if state
            .as_ref()
            .is_some_and(|part| part.transfer != s(&q, "transfer"))
        {
            let _ = send(tx, &json!({"error":"另一个文件正在传输"}), &[]).await;
            continue;
        }
        let offer = q["action"] == "offer";
        let response = match async {
            if q["action"] == "batch" {
                timeout(Duration::from_secs(30), batch(&mut state, &q, body)).await?
            } else {
                timeout(Duration::from_secs(5), body.read_to_end(0)).await??;
                receive(&a, &c, &mut state, q, &mut refs).await
            }
        }
        .await
        {
            Ok(()) if offer => json!({"ok":true,"binary":1}),
            Ok(()) => json!({"ok":true}),
            Err(e) => {
                diagnostics::failure("transfer.receive", &e);
                state = None;
                json!({"error":e.to_string()})
            }
        };
        if send(tx, &response, &[]).await.is_err() {
            return;
        }
    }
}
pub async fn reverse(a: Agent, c: quinn::Connection) -> Result<()> {
    let (tx, rx) = tokio::sync::mpsc::channel(2);
    tokio::spawn(consume(a, c.clone(), rx, None));
    loop {
        let (out, mut input) = c.accept_bi().await?;
        let q = timeout(Duration::from_secs(10), header(&mut input)).await??;
        ensure!(q["op"] == "file");
        tx.try_send((out, q, input))
            .map_err(|_| anyhow::anyhow!("busy"))?;
    }
}
#[test]
fn safe_names() {
    for name in [
        "con.txt",
        "LPT1",
        "NUL.pdf",
        "../x",
        "..",
        "a:b",
        "a\\b",
        "x\n",
        "x\u{202e}",
    ] {
        assert!(filename(name).is_err())
    }
    assert!(filename("资料 1.pdf").is_ok());
}

#[test]
fn window_checks_each_block_including_tail() {
    let mut bytes = vec![7; WINDOW - 1];
    let hashes = digests(&bytes);
    assert_eq!(hashes.len(), 4);
    bytes[BLOCK] += 1;
    let changed = digests(&bytes);
    assert_eq!(hashes[0], changed[0]);
    assert_ne!(hashes[1], changed[1]);
    assert_eq!(hashes[2..], changed[2..]);
}
