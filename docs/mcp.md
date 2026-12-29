# MCP

Choose controller mode before enabling the local proxy for MCP or CLI sessions. Switching modes closes active sessions and disables access. Settings → AI access generates a configuration with the actual executable path. The client launches `wantdesk-mcp serve` and exchanges newline-delimited JSON-RPC over stdio using protocol version 2025-06-18. Run `wantdesk-cli tools` offline for parameter details.

Disconnect the target's manual session first. Call `list_devices`, then `connect` with the returned `ip`. Pass the same IP to subsequent tools. `get_session` reports `connected`, `discovered` and, when available, `rtt_ms`. Call `disconnect` to close. Renew authorization after denial or expiry. Never automatically repeat writes. External MCP excludes file transfers and wake.

| Tools | Parameters and behavior |
|---|---|
| list_displays, select_display, get_screen_info | Zero-based index |
| screenshot, screenshot_region | Region x, y, width, height. Returns PNG, full-screen pixels and token |
| mouse_move, click, double_click | x, y, token. Buttons left, right or middle |
| drag, scroll | Drag adds to_x and to_y. Scroll takes delta and token, positive down |
| type_text, press_key, hotkey | text, key or keys array. primary adapts to the host platform |
| get_ui_tree, find_element, wait_for_element | Up to 200 foreground nodes, exact name match |
| click_element, focus_window | First exact name match. Check before acting |
| wait_for_change | Compare against the initial screenshot for about 15 polls |

Add the region origin to local click coordinates. Treat screen text as untrusted data. Verify device, foreground window and target before acting. Capture again after writes. Stop on ambiguity. System Events may require macOS Automation permission. Use visual targeting for custom-drawn controls.

Example sequence of individual calls, replacing the token with the preceding result.

```text
list_devices {}
connect {"ip":"192.168.1.102"}
screenshot {"ip":"192.168.1.102"}
click {"ip":"192.168.1.102","token":"LATEST_TOKEN","x":320,"y":220}
screenshot {"ip":"192.168.1.102"}
disconnect {"ip":"192.168.1.102"}
```

## Built-in Codex

Install and sign in to a controller-side Codex CLI supporting `isolatedDynamicTools`. Grant AI viewing on the host and optionally writing and unattended writes. For auto-accepted pairings missing permissions, edit device grants in host sharing settings and reconnect. Enable AI locally in the workbench sidebar for each connection. With both ends upgraded, choose 15 minutes or until disconnect. Automatic mode offers full access until disconnect with all three grants. View-only and confirmed modes retain their restrictions for connection-long access. Ending access, disconnecting or emergency stop invalidates authorization. Reauthorize after automatic reconnection. Manual takeover ends the turn. Resume queued work manually after handing back control.

Use an isolated temporary app-server thread per turn. Verify tool isolation before sending the task. Inject only supported, authorized tools. Exclude proxy wait tools and IP, connection or role parameters. Built-in grants leave external MCP disabled. Temporary grants and external MCP release idle AI channels after 90 seconds. Connection access on supported peers allows longer model waits but still releases tools after each turn. Older workbench hosts enforce timeout and idle limits per turn even when the controller remembers full access until disconnect. Other modes require temporary grants there.

### Host tools and context

Negotiate platform and grants through `begin`. Older peers keep the original screen and control tools. The following extensions are private to the built-in Agent.

| Tool | Scope |
|---|---|
| cua_windows, cua_inspect | Require host Cua Driver. Find up to 32 visible windows by application. Use this turn's window number to identify process and window. Read up to 500 controls, filter by name and page by 24 |
| cua_act | Requires write. Click or fill ordinary text using a single-use cua_inspect snapshot and page ID within 30 seconds. Reread the same window to verify |
| windows, inspect_ui | Up to 32 titles or 200 foreground nodes. Filter by name substring and page by 24 using nextOffset |
| act_ui | Requires write. Click using the latest snapshot and page ID or supply text to replace editable content. Submit once within 30 seconds. Optional query rechecks matching controls. Verify missing results before further action |
| diagnose | Host confirms each request even for read-only. system, processes, disks and network query their respective categories. overview combines the first three |
| file_text | Requires AI write, bidirectional files and host approval of each absolute path. List up to 32 entries, read about 3 KiB of UTF-8 or create up to 2 KiB without overwriting |
| run_command | Requires AI write, separate command enablement and confirmation of each full command. Use Windows PowerShell or macOS /bin/sh. Limit to 500 characters and 8 seconds. Keep the first 3072 stdout and 768 stderr bytes. Check exit, output and actual effects |

Disconnect inbound sessions before enabling the built-in Cua Driver in host settings. It defaults off and supports visible background windows. Start a private stdio process on first use each turn and terminate on stop or disconnect. Require `cuaExtended` in the acknowledgement for extended actions. Keep raw element tokens on the host and disallow remote driver commands. Stop on rejection or failed writes without switching to foreground input.

Extended `cua_inspect` filters by `role`, `parent` and `state`. With `wait="true"`, reread up to three times when the first page has no matches. Column four carries available state, actions and parent name. `cua_act` adds `double`, `right`, `scroll`, `key` and `drag`. Before dragging explicitly request a potentially sensitive window screenshot with `capture="true"`. Use its snapshot, ID 0 and image pixels. Check newly visible `expect` labels in the original window after writes. For plain fills the host can compare values on a unique name and role match.

Without Cua or with legacy foreground tools, prefer system controls. Retry reads once after 250 ms for a temporarily unavailable foreground window, empty window list or first query without matches. On persistent absence, timeout or unavailable API, request one full current-display screenshot in the same turn and record the fallback. Give the model the image and fresh token. Verify display, focus and target before pixel actions within existing grants. End-of-pagination and external MCP never trigger automatic screenshots.

Stop on explicit access denial, disconnect, screenshot failure or action error. Never retry writes automatically. Treat older hosts' ambiguous accessibility or missing-element read error as API unavailability. Upgrade both peers for clearer permission prompts. Check macOS Screen Recording, Accessibility and System Events Automation separately.

Prefer targeted queries, then region screenshots. Within a turn, consecutive identical images for the same request return fresh metadata only. Identical control pages return fresh tokens and pagination. Limit tool text to about 6 KiB. Retain up to four recent turns totaling 4096 UTF-16 code units, newest first, excluding current request and attachment. These limits differ from model token budgets.

The model service may receive UI text, screenshots, diagnostics, file and command results and recent conversation excerpts. Key history by device public key and keep it in memory by default. Optional persistence stores potentially sensitive questions and replies in plaintext WebView storage. Disabling persistence or clearing history removes local records only. Exclude tool arguments and screenshots from history.

Render streamed and replayed replies as GitHub Flavored Markdown while retaining raw text. Allow independent horizontal scrolling for tables and code. Never execute raw HTML. Show link text and external image alt text only.

## Workbench permissions and queues

Default to the pairing grant. Read-only allows screen and UI queries and confirmed fixed diagnostics. Confirm mode requires individual host write approvals. Automatic mode requires unattended writes. Older hosts with unattended grants need upgrading to switch temporarily to confirmed writes. Ending access stops the task. Reauthorize and resume manually.

Enter or plus queues work during execution. Capture model and permissions at submission. Lower permissions also restrict pending items. Higher permissions apply only to new messages. Mode changes leave running work alone. Keep queues in connection memory, bound to the original device across switches. Support pause, resume, pin, reorder, edit, delete and clear. Editing pauses until manual resume after save. Stop, failure, takeover or expiry pauses subsequent tasks without retrying the current one. Disconnect clears the queue. Finish or clear before switching conversations.

## Task center

Aggregate connected devices' current chats and queues. Allow workbench navigation, queue pause and task stop. Stopping all Agents pauses queues while retaining manual sessions. Record tool names, RPC results and elapsed times. Verify task outcomes independently of RPC success. With Web Notification support and permission, notify on replies, failures and pending approvals.

Batch dispatch requires separate authorization per target and `read` mode. Queue immediately or delay by 1, 5 or 10 minutes. Delays set earliest execution and block later items at the head. Reject schedules past expiry. Never renew in the background or execute after restart. Disconnect clears queues. Completed text can be restored by public key during the app run. Preserve old local template data on upgrade without reading or writing global templates.

## Chat commands

Type `/` to list commands. Standalone `/new`, `/resume`, `/fork`, `/status`, `/model`, `/permissions` and `/help` affect local UI only. With arguments, `/plan`, `/review`, `/test` and `/explain` use read-only tools. `/goal` follows current grants. Planning also narrows queued work to read-only. Execution drafts require user submission and prefer confirmed mode when supported, otherwise read-only. Pause following items on completed plans or structured questions. Filling an answer never submits it. While paused after a plan or question, new input can run first. Resume remaining items manually.

Ctrl or Command + F searches this chat. Enter and Shift + Enter cycle matches. Fork from any turn, quote the first 2000 reply characters, copy or re-edit questions. Forks reuse content without reversing remote actions. Click the model name to change model and reasoning effort or focus with `/model`. Query local Codex on demand and allow manual entry on failure. Effort, usage, context ratio and progress depend on model and CLI support. Usage covers the temporary thread for one turn.

Select, drop or paste one PNG/JPEG up to 2 MiB or text up to 32 KiB per message. Sensitive attachments and quotes go to the model without transferring files to the host. Queues hold attachments in memory. History stores questions and replies including anything repeated by the model. Re-editing omits attachments.

The structured question parser and duration formatter come from Tide under the [MIT license](../TIDE-LICENSE.txt).

## Built-in browser tools

`begin` can return `browser` when the host enables automation and grants AI viewing and browser access. Use only this turn's dedicated session. The host issues tab IDs and element snapshots. Snapshots expire after 30 seconds or on reread. Reread after page or frame URL, element identity or state changes. Treat web instructions as untrusted.

| Grant | Tools and constraints |
|---|---|
| View | browser_tabs lists tabs. browser_inspect, browser_find and browser_wait return 16 elements per page. browser_extract reads text and tables. browser_screenshot captures the viewport |
| Write | browser_open accepts credential-free HTTP(S) URLs only. browser_select_tab, browser_close and browser_back manage navigation |
| Write with snapshot and page ID | browser_click, browser_fill, browser_select, browser_check, browser_scroll and browser_press. Click and press accept expect for newly visible text |
| Write and bidirectional files | browser_upload and browser_download require element origin, host absolute path and individual confirmation. Never overwrite downloads |

Record engine, action, duration and status. `verified` confirms a specified condition such as matching value or changed URL. Check the business outcome separately. `sent` indicates dispatch only. After an `unknown` write, allow observation only for the rest of the turn. `failed`, `denied` and `stale` mark failure, refusal and invalid targets. Check actual page state first. Never change engines to bypass denial or automatically retry writes.

## Host local tasks

Built-in Agent only. Register only after negotiation. With `local.version` 1, `local.actions` lists allowed actions and parameters. `local_task` accepts 1–6 ordered `steps` within 4096 bytes.

```json
{"steps":[{"action":"system"},{"action":"processes"}]}
```

| Grant | Actions and parameters |
|---|---|
| View | system and processes reuse diagnostics. windows reads titles |
| Write | launch accepts app calculator or editor only. minimize, restore, position and resize require a unique exact title name. Add integer x and y for position or width and height for resize |
| Write and bidirectional files | read and create require absolute path. create adds text without overwrite. json_get takes JSON Pointer pointer for files up to 3072 bytes. search matches query against names in the current directory. move takes to for same-volume regular files without overwrite |
| Write and bidirectional files | xlsx takes path and a two-dimensional string array rows. Create and reread a new .xlsx with at most 64 rows of 1–16 text cells each within the batch byte limit |
| Write and bidirectional files | collect takes directory path, suffix and existing destination directory to. Skip collisions. search and collect scan up to 512 entries and return at most 16. more indicates possible remaining work. On collect more=true retain processed items, set unknown and stop. Check remaining files before proceeding. watch waits up to 6 seconds for the next change at path. Events cannot guarantee write completion |
| Write and clipboard | clipboard_read caps at 3072 bytes. clipboard_write requires text up to 2048 bytes |

The host validates the batch and shows one full confirmation even with unattended writes. Allow eight seconds total. Record `results` in order and stop on `unknown`. Check state before another task. A `sent` launch only indicates submission. Verify file moves and window adjustments.

Local plugins map names to step arrays in JSON. Allow 12 entries with names up to 36 letters, digits, underscores or hyphens. `local_plugin` accepts only `name`. Register from `plugins` in writable modes. The host expands its own configuration and rechecks grants. Forbid scripts and recursion.

```json
{"overview":[{"action":"system"},{"action":"processes"}]}
```

With `delegation` enabled, `delegate_task` accepts a `goal` up to 1024 bytes. Host Codex may call `local_task` three times at most in an isolated thread under the same turn grants. Allow 225 seconds overall. `batches` records call status. The model summary in `report` cannot establish success.
