//! Private per-turn stdio runtime. No system PATH, daemon, or remote MCP passthrough.
use super::{desktop, s, *};
use std::path::PathBuf;
use tokio::process::Child;

pub fn version() -> String {
    let lock: V = serde_json::from_str(include_str!("../../scripts/cua.json")).expect("Cua pin");
    s(&lock, "version").to_owned()
}

fn binary() -> Option<PathBuf> {
    let file = if cfg!(windows) {
        "cua-driver.exe"
    } else {
        "cua-driver"
    };
    let path = std::env::current_exe().ok()?.with_file_name(file);
    #[cfg(debug_assertions)]
    let path = if !path.is_file() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/cua")
            .join(file)
    } else {
        path
    };
    (path.is_file() && (!cfg!(windows) || path.with_file_name("cua-driver-uia.exe").is_file()))
        .then_some(path)
}

pub fn installed() -> bool {
    binary().is_some()
}

pub(crate) struct Runtime {
    _child: Child,
    input: ChildStdin,
    output: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    seq: u64,
    windows: Vec<V>,
    snapshot: desktop::Snapshot,
    observed: Instant,
    labels: Vec<String>,
    pub(crate) image: Vec<u8>,
}

impl Runtime {
    pub(crate) async fn start() -> Result<Self> {
        let mut cmd = Command::new(binary().context("未找到内置 Cua Driver，请更新应用")?);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd
            .args(["mcp", "--direct", "--embedded"])
            .env("DO_NOT_TRACK", "1")
            .env("CUA_DRIVER_RS_TELEMETRY_ENABLED", "false")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("无法启动内置 Cua Driver")?;
        let mut runtime = Self {
            input: child.stdin.take().context("Cua stdin")?,
            output: BufReader::new(child.stdout.take().context("Cua stdout")?).lines(),
            _child: child,
            seq: 0,
            windows: vec![],
            snapshot: Default::default(),
            observed: Instant::now(),
            labels: vec![],
            image: vec![],
        };
        let init = runtime.request("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"wantdesk","version":env!("CARGO_PKG_VERSION")}})).await?;
        ensure!(
            init["serverInfo"]["name"] == "cua-driver"
                && init["serverInfo"]["version"] == version(),
            "内置 Cua Driver 版本不匹配，请重新安装应用"
        );
        write(
            &mut runtime.input,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )
        .await?;
        Ok(runtime)
    }

    async fn request(&mut self, method: &str, params: V) -> Result<V> {
        self.seq += 1;
        let id = self.seq;
        tokio::time::timeout(Duration::from_secs(18),async {
            write(&mut self.input,json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})).await?;
            loop {
                let line=self.output.next_line().await?.context("Cua Driver 已退出")?;
                let mut reply:V=serde_json::from_str(&line)?;
                if reply["id"]!=id { continue; }
                ensure!(reply["error"].is_null(),"Cua Driver 请求失败，请核对驱动版本");
                let result=reply["result"].take();
                if result["isError"]==true {
                    bail!("{}",match s(&result["structuredContent"],"code") {
                        "window_id_not_found"|"window_owner_pid_mismatch"|"stale_revision"|"stale_element_token"=>"Cua 目标已变化，请重新读取窗口",
                        _=>"Cua Driver 拒绝或未完成操作，请检查被控端授权和窗口状态，勿重复输入",
                    });
                }
                return Ok(result)
            }
        }).await.context("Cua Driver 超时，请先核验操作结果")?
    }

    async fn call(&mut self, tool: &str, args: V) -> Result<V> {
        let mut result = self
            .request("tools/call", json!({"name":tool,"arguments":args}))
            .await?;
        Ok(result["structuredContent"].take())
    }

    pub(crate) async fn read(&mut self, q: &V) -> Result<V> {
        self.observe(q, None).await
    }
    async fn observe(&mut self, q: &V, verify: Option<&V>) -> Result<V> {
        self.snapshot = Default::default();
        self.image.clear();
        if q["op"] == "cua_windows" {
            self.windows.clear();
            let mut args = json!({"on_screen_only":true});
            if let Some(app) = q["app"].as_str() {
                ensure!(app.len() <= 256);
                args["app"] = json!(app);
            }
            let data = self.call("list_windows", args).await?;
            for w in data["windows"]
                .as_array()
                .context("Cua 窗口列表不可用")?
                .iter()
                .filter(|w| {
                    w["pid"].is_u64()
                        && w["window_id"].is_u64()
                        && !matches!(s(w, "kind"), "passive_popup" | "window_sharing_indicator")
                })
                .take(32)
            {
                self.windows.push(json!({"window":self.windows.len().to_string(),"pid":w["pid"],"window_id":w["window_id"],"app":desktop::clip(s(w,"app_name"),64),"title":desktop::clip(s(w,"title"),96)}));
            }
            return Ok(json!({"windows":self.windows}));
        }
        let window = self
            .windows
            .iter()
            .find(|w| w["window"] == q["window"])
            .context("请先用 Cua 列出窗口")?
            .clone();
        let capture = q["capture"] == "true";
        let args = json!({"pid":window["pid"],"window_id":window["window_id"],"tree_format":"elements","max_elements":500,"include_screenshot":capture,"screenshot_format":"png"});
        let mut response = self
            .request(
                "tools/call",
                json!({"name":"get_window_state","arguments":args}),
            )
            .await?;
        let data = response["structuredContent"].take();
        ensure!(
            data["degraded_reason"] != "screen_locked",
            "请在被控端解锁屏幕"
        );
        let tree = elements(&data, &window)?;
        self.labels = tree
            .as_array()
            .unwrap()
            .iter()
            .map(|v| s(v, "name").to_owned())
            .collect();

        self.observed = Instant::now();
        let mut page = if capture {
            let image = response["content"]
                .as_array()
                .and_then(|blocks| {
                    blocks
                        .iter()
                        .find(|b| b["type"] == "image" && b["mimeType"] == "image/png")
                })
                .context("未返回窗口截图")?;
            let bytes = B64.decode(s(image, "data"))?;
            let (w, h) = image::ImageReader::with_format(
                std::io::Cursor::new(&bytes),
                image::ImageFormat::Png,
            )
            .into_dimensions()?;
            ensure!(
                data["screenshot_frame_valid"] != false
                    && data["screenshot_width"] == w
                    && data["screenshot_height"] == h,
                "窗口截图尺寸不一致"
            );
            self.image = bytes;
            let mut page = self.snapshot.page(
                &json!({}),
                json!([{"role":"window","name":"drag","width":w,"height":h,"window":window}]),
            )?;
            page["width"] = json!(w);
            page["height"] = json!(h);
            page
        } else {
            self.snapshot.page(q, tree)?
        };
        // Compare only on the host. Never send current values to the model.
        if let Some(action) = verify.filter(|a| a["text"].is_string()) {
            let el = &action["element"];
            let mut candidates = data["elements"].as_array().unwrap().iter().filter(|row| {
                row["role"] == el["role"]
                    && row["label"] == el["name"]
                    && row["is_password"] != true
                    && !s(row, "subrole").to_lowercase().contains("secure")
            });
            let exact = candidates
                .next()
                .is_some_and(|row| row["value"] == action["text"])
                && candidates.next().is_none();
            page["valueMatched"] = json!(exact);
        }
        page["window"] = window;
        Ok(page)
    }

    pub(crate) fn resolve(&mut self, q: &V) -> Result<V> {
        let element = self.snapshot.resolve(q)?;
        ensure!(
            element["width"].is_number() == (q["action"] == "drag"),
            "拖动需要本轮窗口截图"
        );
        Ok(element)
    }

    pub(crate) async fn act(&mut self, action: &V) -> Result<V> {
        ensure!(
            self.observed.elapsed() < Duration::from_secs(30),
            "Cua 快照已过期，请重新读取"
        );
        let (tool, args) = action_args(action)?;
        let win = &action["element"]["window"];
        let expected = s(action, "expect");
        let new_label = !expected.is_empty() && !self.labels.iter().any(|v| v == expected);
        self.call(tool, args).await?;
        let query = json!({"op":"cua_inspect","window":win["window"],"query":expected});
        let check_value = expected.is_empty() && action["text"].is_string();
        let mut matched = false;
        let mut observation = V::Null;
        for i in 0..if new_label || check_value { 3 } else { 1 } {
            if i > 0 {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            let Ok(page) = self.observe(&query, Some(action)).await else {
                break;
            };
            matched = (new_label && self.labels.iter().any(|v| v == expected))
                || (check_value && page["valueMatched"] == true);
            observation = page;
            if matched {
                break;
            }
        }
        Ok(
            json!({"actionSent":true,"status":if matched{"verified"}else{"unknown"},"verification":{"type":if check_value{"field_value"}else{"new_control"},"matched":matched},"observation":observation}),
        )
    }
}

fn action_args(q: &V) -> Result<(&'static str, V)> {
    let el = &q["element"];
    let kind = s(q, "action");
    if kind.is_empty() || kind == "click" {
        return input_args(el, q.get("text"));
    }
    ensure!(q.get("text").is_none(), "动作参数冲突");
    if kind == "drag" {
        let mut args = json!({"pid":el["window"]["pid"],"window_id":el["window"]["window_id"],"delivery_mode":"background"});
        for key in ["from_x", "from_y", "to_x", "to_y"] {
            let n = s(q, key).parse::<u32>()?;
            let bound = if key.ends_with('x') {
                "width"
            } else {
                "height"
            };
            ensure!(
                u64::from(n) < el[bound].as_u64().unwrap_or(0),
                "拖动超出窗口范围"
            );
            args[key] = json!(n);
        }
        return Ok(("drag", args));
    }
    let (_, mut args) = input_args(el, None)?;
    args["delivery_mode"] = json!("background");
    let tool = match kind {
        "double" => {
            args["count"] = json!(2);
            "click"
        }
        "right" => {
            args["button"] = json!("right");
            "click"
        }
        "scroll" => {
            ensure!(matches!(
                s(q, "direction"),
                "up" | "down" | "left" | "right"
            ));
            args["direction"] = q["direction"].clone();
            "scroll"
        }
        "key" => {
            ensure!(matches!(
                s(q, "key"),
                "Enter" | "Tab" | "Escape" | "ArrowUp" | "ArrowDown"
            ));
            args["key"] = q["key"].clone();
            "press_key"
        }
        _ => bail!("不支持的 Cua 操作"),
    };
    Ok((tool, args))
}

fn info(row: &V, parents: &std::collections::HashMap<u64, String>) -> V {
    let mut info = json!({});
    for key in ["enabled", "focused", "selected", "checked", "expanded"] {
        if row[key].is_boolean() {
            info[key] = row[key].clone()
        }
    }
    if let Some(parent) = row["parent_index"].as_u64().and_then(|id| parents.get(&id)) {
        info["parent"] = json!(desktop::clip(parent, 64))
    }
    if let Some(list) = row["actions"].as_array() {
        info["actions"] = json!(list
            .iter()
            .filter_map(V::as_str)
            .filter(|x| x.len() <= 32)
            .take(5)
            .collect::<Vec<_>>())
    }
    info
}

fn elements(data: &V, window: &V) -> Result<V> {
    let rows = data["elements"].as_array().context("Cua 控件树不可用")?;
    let mut tree = vec![];
    let mut parents = std::collections::HashMap::new();
    for row in rows.iter().take(500) {
        let role = s(row, "role");
        let token = s(row, "element_token");
        if token.is_empty()
            || role.to_lowercase().contains("secure")
            || s(row, "subrole").to_lowercase().contains("secure")
            || row["is_password"] == true
        {
            continue;
        }
        if let Some(id) = row["element_index"].as_u64() {
            parents.insert(id, desktop::clip(s(row, "label"), 64));
        }
        tree.push(json!({"role":role,"name":desktop::clip(s(row,"label"),256),"token":token,"window":window,"info":info(row,&parents)}));
    }
    Ok(V::Array(tree))
}

fn input_args(element: &V, text: Option<&V>) -> Result<(&'static str, V)> {
    let token = element["token"].as_str().context("Cua 控件令牌已失效")?;
    if let Some(t) = text {
        ensure!(t.as_str().is_some_and(|v| v.len() <= 4096));
        ensure!(
            matches!(
                s(element, "role"),
                "AXTextField"
                    | "AXTextArea"
                    | "TextField"
                    | "TextArea"
                    | "Edit"
                    | "ControlType.Edit"
                    | "textbox"
            ),
            "仅允许填写普通文本控件"
        );
        Ok(("set_value", json!({"element_token":token,"value":t})))
    } else {
        Ok(("click", json!({"element_token":token})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_stay_local_and_secure_fields_are_hidden() {
        let data = json!({"elements":[
            {"role":"AXTextField","label":"Search","element_token":"s00000001:1","value":"private"},
            {"role":"AXTextField","subrole":"AXSecureTextField","element_token":"s00000001:2"},
            {"role":"Edit","is_password":true,"element_token":"s00000001:3"}
        ]});
        let tree = elements(&data, &json!({"pid":8,"window_id":2})).unwrap();
        assert_eq!(tree.as_array().unwrap().len(), 1);
        let mut snap = desktop::Snapshot::default();
        let page = snap.page(&json!({}), tree).unwrap();
        assert!(!page.to_string().contains("s00000001"));
        let request = json!({"snapshot":page["snapshot"],"id":"0","token":"forged"});
        let row = snap.resolve(&request).unwrap();
        assert!(snap.resolve(&request).is_err());
        assert!(row["value"].is_null());
        assert_eq!(
            input_args(&row, None).unwrap(),
            ("click", json!({"element_token":"s00000001:1"}))
        );
        assert_eq!(
            input_args(&row, Some(&json!("abc"))).unwrap(),
            (
                "set_value",
                json!({"element_token":"s00000001:1","value":"abc"})
            )
        );
        assert!(input_args(&json!({"role":"AXButton","token":"x"}), Some(&json!("abc"))).is_err());
    }

    #[test]
    fn bounded_background_actions() {
        let mut q = json!({"element":{"width":100,"height":50,"window":{"pid":8,"window_id":7}},"action":"drag","from_x":"1","from_y":"2","to_x":"99","to_y":"49"});
        let (_, args) = action_args(&q).unwrap();
        assert_eq!(args["window_id"], 7);
        assert_eq!(args["delivery_mode"], "background");
        q["to_x"] = json!("100");
        assert!(action_args(&q).is_err());
        assert!(
            action_args(&json!({"element":{"token":"x"},"action":"key","key":"Ctrl+V"})).is_err()
        );
    }
    #[test]
    fn filter_state_and_parent() {
        let data = json!({"elements":[
          {"role":"group","label":"panel","element_token":"a","element_index":1},
          {"role":"button","label":"Save","parent_index":1,"enabled":true,"element_token":"b","value":"private"}
        ]});
        let tree = elements(&data, &V::Null).unwrap();
        let page = desktop::Snapshot::default()
            .page(
                &json!({"state":"enabled","role":"button","parent":"panel"}),
                tree,
            )
            .unwrap();
        assert_eq!(page["rows"][0][2], "Save");
        assert!(!page.to_string().contains("private"));
    }

    #[tokio::test]
    #[ignore = "requires staged Cua Driver"]
    async fn embedded_contract() -> Result<()> {
        let mut runtime = Runtime::start().await?;
        let registry = runtime.request("tools/list", json!({})).await?;
        let tools = registry["tools"].as_array().context("missing registry")?;
        for name in [
            "list_windows",
            "get_window_state",
            "click",
            "set_value",
            "drag",
            "press_key",
            "scroll",
        ] {
            ensure!(tools.iter().any(|t| t["name"] == name), "missing {name}");
        }
        let result = runtime
            .call("list_windows", json!({"pid":2147483646}))
            .await?;
        ensure!(result["windows"] == json!([]));
        Ok(())
    }
}
