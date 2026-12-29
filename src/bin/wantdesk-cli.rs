use wantdesk::*;
#[tokio::main]
async fn main() -> Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    let result = match arg.as_str() {
        "tools" => mcp::tools(),
        "displays" => platform::displays()?,
        "" | "help" => {
            println!("wantdesk-cli displays | tools | '{{\"op\":\"list_devices\"}}'");
            return Ok(());
        }
        _ => mcp::call(serde_json::from_str(&arg)?).await?,
    };
    println!("{result:#}");
    Ok(())
}
