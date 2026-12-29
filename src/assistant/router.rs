use super::*;
pub(super) fn engine(op: &str) -> &'static str {
    match op {
        x if x.starts_with("browser_") => "browser",
        x if x.starts_with("cua_") => "cua",
        "inspect_ui" | "act_ui" | "windows" | "get_ui_tree" | "find_element" | "focus_window"
        | "click_element" => "native",
        "local_plugin" | "delegate_task" | "local_task" | "diagnose" | "file_text"
        | "run_command" => "system",
        _ => "vision",
    }
}
pub(super) fn extend(tools: &mut Vec<V>, host: &V, read: bool) {
    if host["delegation"] == true && host["local"]["version"] == 1 {
        tools.push(local::delegate_tool())
    }
    if !read && host["plugins"].as_array().is_some_and(|a| !a.is_empty()) {
        tools.push(local::plugin_tool(&host["plugins"]));
    }
    tools.extend(local::tool(host, read));
    if host["cuaExtended"] == true {
        for tool in tools.iter_mut() {
            let (keys,desc)=match s(tool,"name"){
 "cua_act"=>("action key direction from_x from_y to_x to_y expect","One-use snapshot and id. Default click or fill with text. action: double, right, scroll (direction), key (Enter/Tab/Escape/ArrowUp/ArrowDown), drag (capture=true snapshot id 0, window image pixel strings from_x/from_y/to_x/to_y). expect = new exact control label. Never repeat an uncertain write."),
 "cua_inspect"=>("role state parent wait capture","Read window. Optional query, role, parent, state (enabled/focused/selected), wait=true for brief polling. Rows [id,role,name,info?]. For drag only, capture=true returns a window screenshot instead."),
 _=>continue
 };
            tool["description"] = json!(desc);
            for k in keys.split_whitespace() {
                tool["inputSchema"]["properties"][k] = json!({"type":"string"});
            }
        }
    }
    if host["browser"] == true {
        tools.extend(browser::tools(read, host["files"] == true))
    }
}
pub(super) fn may_fallback(op: &str) -> bool {
    matches!(
        op,
        "inspect_ui" | "windows" | "find_element" | "get_ui_tree"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_and_cua_require_negotiation() {
        let legacy = super::super::functions(false, &json!({"desktop":"windows","cua":true}));
        assert!(legacy.iter().all(|v| !s(v, "name").starts_with("browser_")
            && v["inputSchema"]["properties"]["capture"].is_null()));
        let host = json!({"desktop":"macos","browser":true,"cua":true,"cuaExtended":true});
        let has = |read, op: &str| {
            super::super::functions(read, &host)
                .iter()
                .any(|v| v["name"] == op)
        };
        assert!(has(true, "browser_tabs") && !has(true, "browser_open"));
        assert!(has(false, "browser_fill") && !has(false, "browser_upload"));
        assert!(!may_fallback("browser_find") && !may_fallback("cua_inspect"));
    }
}

pub(super) fn observation(op: &str) -> bool {
    matches!(
        op,
        "browser_tabs"
            | "browser_inspect"
            | "browser_wait"
            | "browser_find"
            | "browser_extract"
            | "browser_screenshot"
            | "cua_windows"
            | "cua_inspect"
            | "windows"
            | "inspect_ui"
            | "list_displays"
            | "get_screen_info"
            | "screenshot"
            | "screenshot_region"
            | "diagnose"
    )
}
