//! Recovery for built-in desktop tools. Only reads may be retried or substituted.
use super::*;

type Reply = Result<(V, Vec<u8>)>;

fn visual_reason(q: &V, reply: &Reply) -> Option<&'static str> {
    let op = s(q, "op");
    if !router::may_fallback(op) {
        return None;
    }
    match reply {
        Err(e) => match e.to_string().as_str() {
            platform::UI_UNAVAILABLE | "辅助功能不可用或未找到元素" => {
                Some("ui_unavailable")
            }
            platform::UI_TIMEOUT => Some("ui_timeout"),
            platform::UI_NO_WINDOW => Some("no_foreground_window"),
            _ => None,
        },
        Ok((v, _)) => {
            let empty = match op {
                "inspect_ui" => {
                    q["offset"].as_u64().unwrap_or(0) == 0
                        && v["rows"].as_array().is_some_and(Vec::is_empty)
                }
                "find_element" => v.is_null(),
                _ => v.as_array().is_some_and(Vec::is_empty),
            };
            empty.then_some("no_match")
        }
    }
}

pub(super) async fn execute<F, Fut>(q: &V, call: F, emit: &impl Fn(V), trace: u64) -> Reply
where
    F: Fn(V) -> Fut,
    Fut: std::future::Future<Output = Reply>,
{
    let mut request = q.clone();
    let mut visual = None;
    let mut retried = false;
    loop {
        let op = s(&request, "op");
        let stage = match op {
            x if x.starts_with("browser_") => "tool.browser",
            x if x.starts_with("cua_") => "tool.cua",
            "screenshot" | "screenshot_region" => "tool.capture",
            "get_ui_tree" | "find_element" | "windows" | "inspect_ui" | "act_ui"
            | "click_element" | "focus_window" => "tool.accessibility",
            "list_displays" | "select_display" | "get_screen_info" => "tool.display",
            "local_plugin" | "delegate_task" | "local_task" => "tool.local",
            _ => "tool.input",
        };
        emit(json!({"tool":if visual.is_some() {"visual_fallback"} else {op}}));
        let started = Instant::now();
        let reply = call(request.clone()).await;
        let elapsed = started.elapsed().as_millis();
        diagnostics::record(
            stage,
            trace,
            reply.as_ref().err().map(|e| e.to_string()).as_deref(),
            elapsed,
        );
        let event = metrics::event(op, &request, elapsed, &reply);
        emit(event.clone());
        if let Some(reason) = visual {
            let (mut meta, bytes) = reply.map_err(|e| anyhow::anyhow!("截图定位失败：{e}"))?;
            ensure!(
                meta["token"].is_string() && !bytes.is_empty(),
                "未获得有效的屏幕截图"
            );
            meta["visualFallback"] = json!(reason);
            return Ok((meta, bytes));
        }
        let Some(reason) = visual_reason(q, &reply) else {
            return reply.map(|(mut meta, bytes)| {
                if let Some(obj) = meta.as_object_mut() {
                    for key in ["engine", "action", "status", "elapsedMs"] {
                        obj.entry(key).or_insert_with(|| event[key].clone());
                    }
                }
                (meta, bytes)
            });
        };
        if !retried && matches!(reason, "no_foreground_window" | "no_match") {
            retried = true;
            tokio::time::sleep(Duration::from_millis(250)).await;
            continue;
        }
        visual = Some(reason);
        request = json!({"op":"screenshot","assistant":q["assistant"]});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_recover_writes_denials_or_pagination() {
        for op in [
            "act_ui",
            "click_element",
            "focus_window",
            "click",
            "type_text",
            "run_command",
            "screenshot",
        ] {
            assert_eq!(
                visual_reason(
                    &json!({"op":op}),
                    &Err(anyhow::anyhow!(platform::UI_UNAVAILABLE))
                ),
                None
            );
        }
        for reason in [
            "closed",
            "拒绝",
            "无操作权限",
            platform::UI_DENIED,
            "未知错误",
        ] {
            assert_eq!(
                visual_reason(&json!({"op":"inspect_ui"}), &Err(anyhow::anyhow!(reason))),
                None
            );
        }
        let empty = Ok((json!({"rows":[]}), vec![]));
        assert_eq!(
            visual_reason(&json!({"op":"inspect_ui","offset":24}), &empty),
            None
        );
        assert_eq!(
            visual_reason(&json!({"op":"inspect_ui"}), &empty),
            Some("no_match")
        );
        assert_eq!(
            visual_reason(&json!({"op":"find_element"}), &Ok((V::Null, vec![]))),
            Some("no_match")
        );
        assert_eq!(
            visual_reason(
                &json!({"op":"get_ui_tree"}),
                &Err(anyhow::anyhow!("辅助功能不可用或未找到元素"))
            ),
            Some("ui_unavailable")
        );
    }

    #[tokio::test]
    async fn fallback_uses_same_turn_and_fresh_token_without_forwarding_arguments() {
        let q = json!({"op":"inspect_ui","assistant":"turn","query":"private"});
        let calls = std::cell::RefCell::new(vec![]);
        let events = std::cell::RefCell::new(vec![]);
        let (meta, bytes) = execute(
            &q,
            |req| {
                calls.borrow_mut().push(req.clone());
                std::future::ready(if req["op"] == "screenshot" {
                    Ok((json!({"token":"fresh","pixels":[100,200]}), vec![1]))
                } else {
                    Ok((json!({"rows":[]}), vec![]))
                })
            },
            &|e| events.borrow_mut().push(e),
            0,
        )
        .await
        .unwrap();
        assert_eq!(
            calls.into_inner(),
            vec![q.clone(), q, json!({"op":"screenshot","assistant":"turn"})]
        );
        assert_eq!(meta["token"], "fresh");
        assert_eq!(meta["visualFallback"], "no_match");
        assert_eq!(bytes, vec![1]);
        assert!(events
            .into_inner()
            .iter()
            .any(|e| e["tool"] == "visual_fallback"));
    }

    #[tokio::test]
    async fn transient_window_recovers_without_sending_pixels() {
        let q = json!({"op":"inspect_ui","assistant":"turn"});
        let count = std::cell::Cell::new(0);
        let (meta, bytes) = execute(
            &q,
            |req| {
                assert_eq!(req, q);
                count.set(count.get() + 1);
                std::future::ready(if count.get() == 1 {
                    Err(anyhow::anyhow!(platform::UI_NO_WINDOW))
                } else {
                    Ok((json!({"rows":[["0","Button","Save"]]}), vec![]))
                })
            },
            &|_| {},
            0,
        )
        .await
        .unwrap();
        assert_eq!(count.get(), 2);
        assert_eq!(meta["rows"][0][2], "Save");
        assert!(bytes.is_empty());
    }

    #[tokio::test]
    async fn failed_capture_stops_without_looping() {
        let count = std::cell::Cell::new(0);
        let result = execute(
            &json!({"op":"windows","assistant":"a"}),
            |req| {
                count.set(count.get() + 1);
                assert!(count.get() <= 2);
                std::future::ready(Err(anyhow::anyhow!(if req["op"] == "windows" {
                    platform::UI_TIMEOUT
                } else {
                    "capture failed"
                })))
            },
            &|_| {},
            0,
        )
        .await;
        assert!(result.is_err());
        assert_eq!(count.get(), 2);
    }
}
