//! Opt-in benchmarks for the exact embedded binaries. Never drive the user's desktop.
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::Instant,
};
use wantdesk::{json, Result, V};

#[test]
#[ignore = "requires staged Cua Driver"]
fn cua_startup_p95() -> Result<()> {
    let mut samples = vec![];
    for _ in 0..20 {
        let start = Instant::now();
        let mut child = Command::new(if cfg!(windows) {
            "target/cua/cua-driver.exe"
        } else {
            "target/cua/cua-driver"
        })
        .args(["mcp", "--direct", "--embedded"])
        .env("DO_NOT_TRACK", "1")
        .env("CUA_DRIVER_RS_TELEMETRY_ENABLED", "false")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"benchmark","version":"1"}}});
        writeln!(child.stdin.as_mut().unwrap(), "{init}")?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
        samples.push(start.elapsed().as_millis());
        drop(child.stdin.take());
        child.wait()?;
        let reply: V = serde_json::from_str(&line)?;
        assert_eq!(
            reply["result"]["serverInfo"]["version"],
            wantdesk::assistant::cua::version()
        );
    }
    samples.sort_unstable();
    println!("Cua startup P95 {} ms (20 launches)", samples[18]);
    Ok(())
}
