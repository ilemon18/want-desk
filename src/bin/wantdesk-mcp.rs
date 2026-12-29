use wantdesk::*;
#[tokio::main]
async fn main() -> Result<()> {
    for line in std::io::stdin().lines() {
        let Ok(v) = serde_json::from_str::<V>(&line?) else {
            continue;
        };
        if v.get("id").is_some() {
            println!("{}", mcp::handle(v).await)
        }
    }
    Ok(())
}
