pub mod agent;
pub mod clipboard;
pub mod mcp;
pub mod platform;
pub mod wire;
pub use anyhow::{bail, ensure, Context, Result};
pub use base64::{engine::general_purpose::STANDARD as B64, Engine};
pub use serde_json::{json, Value as V};
pub use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
pub const PORT: u16 = 47931;
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn random() -> Result<[u8; 32]> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("random"))?;
    Ok(bytes)
}
pub fn secret(name: &str, create: bool) -> Result<Vec<u8>> {
    let e = keyring::Entry::new("io.netpilot.local", name)?;
    match e.get_password() {
        Ok(s) => Ok(B64.decode(s)?),
        Err(keyring::Error::NoEntry) if create => {
            let b = random()?;
            e.set_password(&B64.encode(b))?;
            Ok(b.to_vec())
        }
        Err(e) => Err(e.into()),
    }
}
pub mod assistant;
pub mod diagnostics;
#[cfg(target_os = "macos")]
pub mod stream;
#[cfg(windows)]
#[path = "dxgi.rs"]
pub mod stream;
pub mod tailscale;
pub mod transfer;

pub mod drag;
