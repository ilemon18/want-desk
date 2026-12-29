use super::*;
pub(super) fn event(op: &str, q: &V, elapsed: u128, reply: &Result<(V, Vec<u8>)>) -> V {
    let target = ["window", "id", "tab"]
        .iter()
        .find_map(|k| q[*k].as_str())
        .filter(|v| v.len() <= 36 && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'));
    let progress = reply.as_ref().ok().and_then(|(v, _)| {
        if !matches!(op, "local_task" | "local_plugin") {
            return None;
        }
        let total = v["requested"].as_u64()?;
        let attempted = v["results"].as_array()?.len();
        (total <= 6 && attempted as u64 <= total).then_some(format!("{attempted}/{total}"))
    });
    json!({"progress":progress,"engine":router::engine(op),"action":op,"target":target,"status":verify::status(op,reply),"elapsedMs":elapsed,"elapsed":elapsed,"success":reply.is_ok()})
}
