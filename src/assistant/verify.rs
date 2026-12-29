use super::*;
pub(super) fn status(op: &str, reply: &Result<(V, Vec<u8>)>) -> String {
    match reply {
        Ok((v, _)) => v["status"]
            .as_str()
            .filter(|v| {
                matches!(
                    *v,
                    "verified" | "unknown" | "sent" | "failed" | "denied" | "stale"
                )
            })
            .unwrap_or(match op {
                "click" | "double_click" | "scroll" | "drag" | "type_text" | "hotkey"
                | "press_key" | "act_ui" | "click_element" | "focus_window" | "mouse_move" => {
                    "sent"
                }
                _ => "verified",
            })
            .into(),
        Err(e) => {
            let message = e.to_string();
            if ["失效", "已变化", "过期", "重新读取"]
                .iter()
                .any(|s| message.contains(s))
            {
                "stale"
            } else if ["拒绝", "未授权", "权限"]
                .iter()
                .any(|s| message.contains(s))
            {
                "denied"
            } else if message.contains("超时") {
                "unknown"
            } else {
                "failed"
            }
            .into()
        }
    }
}
