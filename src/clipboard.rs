//! One ordered exchange at a time. Only OS change counters survive a round trip.
use crate::*;
use ring::digest::{digest, SHA256};

#[cfg(not(test))]
#[cfg(target_os = "macos")]
fn revision() -> u64 {
    extern "C" {
        fn wantdesk_clipboard_revision() -> u64;
    }
    unsafe { wantdesk_clipboard_revision() }
}
#[cfg(all(windows, not(test)))]
fn revision() -> u64 {
    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
    }
    unsafe { GetClipboardSequenceNumber() as u64 }
}

const CONFLICT: &str = "两端剪贴板均有变化，请手动发送或接收";
fn validate(text: &str) -> Result<()> {
    ensure!(
        text.len() < 65536 && !text.contains('\0'),
        "剪贴板文本过长或格式不支持"
    );
    Ok(())
}
#[cfg(not(test))]
fn read(version: u64) -> Result<String> {
    let text = arboard::Clipboard::new()?
        .get_text()
        .context("请复制纯文本后重新开启同步")?;
    validate(&text)?;
    ensure!(revision() == version, "{CONFLICT}");
    Ok(text)
}
#[cfg(not(test))]
fn apply(version: u64, text: &str) -> Result<u64> {
    validate(text)?;
    let mut cb = arboard::Clipboard::new()?;
    ensure!(revision() == version, "{CONFLICT}");
    cb.set_text(text.to_owned())?;
    let after = revision();
    ensure!(cb.get_text()? == text, "{CONFLICT}");
    Ok(after)
}

#[derive(Default)]
pub struct SyncState {
    key: String,
    seq: u64,
    baseline: u64,
}
impl SyncState {
    pub fn start(key: &str) -> Result<Self> {
        ensure!(!key.is_empty() && key.len() <= 64);
        Ok(Self {
            key: key.into(),
            seq: 0,
            baseline: revision(),
        })
    }
    pub fn matches(&self, key: &str) -> bool {
        !key.is_empty() && self.key == key
    }
    pub fn request(&self, key: &str) -> Result<(V, u64)> {
        ensure!(self.matches(key));
        let current = revision();
        let mut q = json!({"op":"clipboard_sync","key":key,"seq":self.seq});
        if self.seq > 0 && current != self.baseline {
            q["text"] = json!(read(current)?);
        }
        Ok((q, current))
    }
    pub fn respond(&mut self, q: &V) -> Result<V> {
        let key = q["key"].as_str().context("同步已结束")?;
        let seq = q["seq"].as_u64().context("同步已结束")?;
        if seq == 0 {
            *self = Self::start(key)?;
        }
        ensure!(
            self.matches(key) && self.seq == seq && seq < u64::MAX,
            "同步已结束"
        );
        let mut reply = json!({"seq":seq+1});
        if seq > 0 {
            let current = revision();
            let changed = current != self.baseline;
            if let Some(text) = q["text"].as_str() {
                validate(text)?;
                if changed {
                    same(&read(current)?, text)?;
                    self.baseline = current;
                } else {
                    self.baseline = apply(current, text)?;
                }
            } else if changed {
                reply["text"] = json!(read(current)?);
                self.baseline = current;
            }
        }
        self.seq += 1;
        Ok(reply)
    }
    pub fn finish(&mut self, key: &str, current: u64, reply: &V) -> Result<bool> {
        ensure!(
            self.matches(key) && reply["seq"] == self.seq + 1,
            "同步已结束"
        );
        if self.seq > 0 {
            self.baseline = if let Some(text) = reply["text"].as_str() {
                apply(current, text)?
            } else {
                // Preserve the sampled revision so a copy during the RPC remains pending.
                current
            };
        }
        self.seq += 1;
        Ok(self.baseline == revision())
    }
}
fn same(a: &str, b: &str) -> Result<()> {
    ensure!(
        digest(&SHA256, a.as_bytes()).as_ref() == digest(&SHA256, b.as_bytes()).as_ref(),
        "{CONFLICT}"
    );
    Ok(())
}

#[cfg(test)]
use tests::{apply, read, revision};

#[cfg(test)]
mod tests {
    thread_local! {static BOARD: std::cell::RefCell<(u64,String)> = Default::default();}
    pub(super) fn revision() -> u64 {
        BOARD.with(|b| b.borrow().0)
    }
    pub(super) fn read(version: u64) -> Result<String> {
        ensure!(version == revision());
        Ok(BOARD.with(|b| b.borrow().1.clone()))
    }
    pub(super) fn apply(version: u64, text: &str) -> Result<u64> {
        validate(text)?;
        ensure!(version == revision());
        BOARD.with(|b| *b.borrow_mut() = (version + 1, text.into()));
        Ok(version + 1)
    }
    fn board(v: u64, t: &str) {
        BOARD.with(|b| *b.borrow_mut() = (v, t.into()));
    }
    #[test]
    fn bidirectional_without_echo() -> Result<()> {
        board(1, "local");
        let mut local = SyncState::start("k")?;
        let mut host = SyncState::default();
        let (q, v) = local.request("k")?;
        assert!(q.get("text").is_none());
        board(10, "host");
        let r = host.respond(&q)?;
        assert!(r.get("text").is_none());
        board(1, "local");
        local.finish("k", v, &r)?;
        board(2, "新文本");
        let (q, v) = local.request("k")?;
        board(10, "host");
        let r = host.respond(&q)?;
        assert_eq!(read(11)?, "新文本");
        board(2, "新文本");
        local.finish("k", v, &r)?;
        let (q, v) = local.request("k")?;
        assert!(q.get("text").is_none());
        board(12, "reply");
        let r = host.respond(&q)?;
        board(2, "新文本");
        local.finish("k", v, &r)?;
        assert_eq!(read(3)?, "reply");
        let (q, _) = local.request("k")?;
        assert!(q.get("text").is_none());
        board(12, "reply");
        assert!(host.respond(&q)?.get("text").is_none());
        board(4, "mine");
        let (q, _) = local.request("k")?;
        board(13, "theirs");
        assert!(host.respond(&q).is_err());
        assert_eq!(read(13)?, "theirs");
        Ok(())
    }

    use super::*;
    #[test]
    fn text_limits_and_conflicts() {
        assert!(validate(&"中".repeat(21845)).is_ok());
        assert!(validate(&"😀".repeat(16384)).is_err());
        assert!(validate("x\0y").is_err());
        assert!(same("中\n😀", "中\n😀").is_ok());
        assert!(same("first", "second").is_err());
    }
    #[test]
    fn copy_during_poll_stays_pending() -> Result<()> {
        board(1, "first");
        let mut local = SyncState::start("k")?;
        local.finish("k", 1, &json!({"seq":1}))?;
        let (_, v) = local.request("k")?;
        board(2, "next");
        assert!(!local.finish("k", v, &json!({"seq":2}))?);
        assert_eq!(local.request("k")?.0["text"], "next");
        Ok(())
    }
    #[test]
    fn reject_stale_rounds() {
        let mut state = SyncState {
            key: "a".into(),
            seq: 2,
            baseline: 5,
        };
        assert!(state.respond(&json!({"key":"a","seq":1})).is_err());
        assert!(state.respond(&json!({"key":"b","seq":2})).is_err());
        assert!(state.finish("a", 5, &json!({"seq":2})).is_err());
    }
}
