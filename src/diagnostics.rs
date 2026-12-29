// Only fixed event labels and classified errors cross the disk boundary.
use crate::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static LOCK: Mutex<()> = Mutex::new(());
static SEQ: AtomicU64 = AtomicU64::new(1);
const LIMIT: u64 = 512 * 1024;
pub fn trace() -> u64 {
    SEQ.fetch_add(1, Ordering::Relaxed)
}
fn path() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("本机数据目录不可用")?
        .join("NetPilot")
        .join("diagnostics.jsonl"))
}
fn classify(message: &str) -> &'static str {
    let s = message.to_lowercase();
    for (class, words) in [
        (
            "stale_target",
            &["目标已变化", "目标已失效", "快照已过期"][..],
        ),
        ("timeout", &["timeout", "timed out", "deadline", "超时"][..]),
        (
            "context_limit",
            &[
                "context length",
                "context window",
                "context_length",
                "上下文过长",
            ],
        ),
        (
            "unsupported_model",
            &[
                "model is not supported",
                "model_not_found",
                "unsupported model",
                "unsupported value",
            ],
        ),
        ("service_unavailable", &["503", "502", "overloaded"]),
        ("identity", &["身份", "校验码"]),
        ("denied", &["拒绝", "denied", "forbidden", "403"]),
        (
            "authorization",
            &["授权", "权限", "登录", "401", "authentication"],
        ),
        ("cancelled", &["停止", "取消"]),
        ("closed", &["closed", "断开", "关闭", "reset"]),
        ("missing", &["not found", "no such", "未找到", "安装"]),
        ("rate_limit", &["429", "rate limit"]),
        ("protocol", &["json", "invalid", "隔离", "协议"]),
        ("integrity", &["校验", "长度"]),
        ("busy", &["busy", "正在", "队列"]),
        ("storage", &["space", "磁盘", "目录"]),
        ("network", &["connect", "network", "dns"]),
        ("process_exit", &["退出", "process"]),
    ] {
        if words.iter().any(|w| s.contains(w)) {
            return class;
        }
    }
    "other"
}
fn append(p: &Path, line: &str, limit: u64) -> Result<()> {
    fs::create_dir_all(p.parent().context("日志目录不可用")?)?;
    if fs::metadata(p).is_ok_and(|m| m.len() >= limit) {
        fs::rename(p, p.with_extension("previous"))?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(p)?;
    writeln!(f, "{line}")?;
    Ok(())
}
fn entry(scope: &'static str, trace: u64, error: Option<&str>, ms: u128) -> String {
    json!({"time":now(),"pid":std::process::id(),"version":env!("CARGO_PKG_VERSION"),"os":std::env::consts::OS,"event":scope,"trace":trace,"error":error.map(classify),"ms":ms}).to_string()
}
pub fn record(scope: &'static str, trace: u64, error: Option<&str>, ms: u128) {
    if cfg!(test) {
        return;
    }
    let Ok(p) = path() else { return };
    let Ok(_lock) = LOCK.lock() else { return };
    if append(&p, &entry(scope, trace, error, ms), LIMIT).is_err() {
        eprintln!("WantDesk 诊断日志写入失败")
    }
}
pub fn failure(scope: &'static str, e: impl std::fmt::Display) -> String {
    let error = e.to_string();
    record(scope, 0, Some(&error), 0);
    error
}
pub fn logs(clear: bool) -> Result<V> {
    let p = path()?;
    let _lock = LOCK.lock().unwrap();
    let mut lines = vec![];
    for file in [p.with_extension("previous"), p.clone()] {
        if clear {
            if file.exists() {
                fs::remove_file(file)?;
            }
            continue;
        }
        if !file.exists() {
            continue;
        }
        ensure!(fs::metadata(&file)?.len() <= LIMIT + 4096, "日志异常过大");
        for line in fs::read_to_string(file)?.lines() {
            if let Ok(v) = serde_json::from_str::<V>(line) {
                lines.push(v)
            }
        }
    }
    Ok(json!({"path":p,"rows":lines.into_iter().rev().take(1000).collect::<Vec<_>>()}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redaction() {
        let row = entry(
            "agent",
            5,
            Some("timeout secret screenshot 10.1.1.1 /Users/private"),
            77,
        );
        assert!(row.contains("timeout"));
        for word in ["secret", "screenshot", "10.1", "private"] {
            assert!(!row.contains(word))
        }
    }
    #[test]
    fn rotation() -> Result<()> {
        let p = PathBuf::from(format!("target/log-test-{}.jsonl", std::process::id()));
        for line in ["one", "two", "three"] {
            append(&p, line, 3)?;
        }
        assert_eq!(fs::read_to_string(&p)?, "three\n");
        assert_eq!(fs::read_to_string(p.with_extension("previous"))?, "two\n");
        fs::remove_file(p.with_extension("previous"))?;
        fs::remove_file(p)?;
        Ok(())
    }
}

pub fn tailscale(status: tailscale::Status) {
    use tailscale::Status::*;
    record(
        match status {
            Checking => return,
            Missing => "tailscale.missing",
            Login => "tailscale.login",
            Stopped => "tailscale.stopped",
            Error => "tailscale.error",
            Running => "tailscale.running",
        },
        0,
        None,
        0,
    )
}
