# Acceptance and regression checks

Prepare the frontend using [desktop builds](release.md#desktop-builds). On an Intel Mac run `npm test --prefix frontend` and `cargo test --locked`. Cover address updates, self filtering, discovery and saved-device deduplication, favorite and recency order, QUIC pairing, unpaired AI rejection, read-only isolation from human writes, revocation, private addressing, Retina and negative origins, shortcut mapping, synthetic PNG crops and JPEG scaling, MCP contracts and 2 MiB loopback responses. Generate test keys in memory without changing real trust stores. Mac cross-checks of Windows types use a temporary Zig toolchain for C dependencies. Use Windows CI for native builds and test installation on Windows.

## Desktop startup

In a macOS WebView, delay the subscription reply and check that the role picker still appears. Withhold the initial status or block the entry script and verify that a loading message and reload action remain visible. Restore normal responses and reload. Confirm that the current role comes from the desktop process.

## Two real machines

Prioritize Mac → Windows and Mac → Mac, then Windows → Windows and Windows → Mac. Use separate test users and non-sensitive desktops.

1. Launch both packages into the role picker. Verify no remembered sharing, including after upgrade. Select controller on one machine and receiver on the other. Check macOS missing recording access, view-only access without accessibility, permission recovery on focus and Windows private firewall guidance. Refresh and connect. Disable sharing and refresh to remove transient results while retaining pairings. Manual refresh must preserve existing connections. Record OS, GPU, DPI and network type. Check discovery time, manual IP, pairing refusal, identity mismatch, matching codes and normal connection. Verify displayed and copied IPs with two adapters. Change networks and disable sharing to check discovery and saved records. New addresses must not inherit old pairing status. Block mDNS and connect manually. Check cards and controls in light and dark modes at minimum size. Verify tray restore, switch cancellation and confirmed switching during a task or retry. Check that trust survives, old sessions close, and neither MCP nor CLI can connect from the receiver.
2. On every display use a grid and text fields to check edges, negative origins, drag, double-click, scroll, Chinese IME, shortcuts and manual clipboard in both directions. Reject old tokens after display changes.
3. Deny all AI permissions, then test view, confirmed writes and unattended writes separately. Check screenshots and crop origins. Click a uniquely named button and verify by recapture. Revocation or emergency stop must invalidate all later calls.
4. Cut networking with the mouse held and check key and button release. Verify cleanup and recovery after reconnect, resolution change, sleep, hotplug, lock and permission removal. Handle lock and UAC locally on the host.
5. Run for eight hours and record CPU, GPU, memory and errors. Measure at least 100 interactions per combination with one high-speed camera capturing click and visible response. Measure P95 separately from toolbar RTT.

Unverified targets are discovery within 5 s, trusted connection and first frame within 2 s each, 1080p at 30 FPS, interaction P95 of 80 ms wired or 150 ms over Wi-Fi and screenshots within 500 ms. JPEG polling limits do not establish achieved FPS.

## Workbench

Build both desktops, run `cargo fmt --check` and keep an older peer for upgrade prompts.

1. Enable sharing and pair. Collapse for two minutes and check for sustained capture or video requests. Test all four permission states, including no authorization. Denied writes must never retry automatically.
2. Run a read and a write against a safe window. Human video must leave AI screenshot tokens unchanged. Take over during write approval. Reject the old approval and keep the desktop usable.
3. Switch devices to check drafts, tool targets, history isolation, Chinese candidates, stop, disconnect and emergency stop. Verify capture release on collapse and no restored text after disabling persistence and restarting.
4. Use the same moving page on both platforms. Compare first frame, displayed FPS, bandwidth, CPU, GPU, memory and camera P95 at multiple frame rates in 720p and 1080p. Repeat resource measurements on a still page.

Frontend tests check video request order and idle throttling. Run `cargo test --locked --lib jpeg_baseline -- --ignored --nocapture` for synthetic software JPEG at quality 78. Warm each size once and compare five-sample medians on the same machine and build profile. Exclude capture, network, Core Image and Canvas.

In an Intel Mac debug build, optimizing image dependencies and caller reduced median encode/decode times from 500/302 ms to 72/10 ms at 720p and 1193/712 ms to 163/26 ms at 1080p. Five frames per size measure local development overhead only. Software encoding at 1080p still exceeds a 30 FPS frame budget. Measure release builds and two-device FPS separately.

## Multiple devices

1. Interrupt both auto-accepted and manually approved sessions. Check timeout backoff, cancellation, manual reconnect, emergency stop and address reuse. Recovery must avoid takeover, AI writes and queue replay. Migrate the same identity to a new address. Edit one device without disturbing unrelated sessions. Verify guests only view this session.
2. Send empty, same-name, over-32-MiB and multiple files both ways. Verify refusal, cancellation, disconnect cleanup and byte equality. Reject peers lacking transfer support and AI channels.
3. Connect two devices. Check absence of global templates and keep input visible during list scrolling. Exercise queue and history expansion, read-only batches, delayed head items, workbench switching, individual and global stop, expiry, notifications and history separation. Test wake only with supported adapters.
4. Compare diagnostics to OS permissions. Degrade and restore networking during motion and record quality changes. Compare macOS hardware H.264, JPEG and fallback without WebCodecs across display changes, fullscreen, still images and sleep.

## Agent and logs

1. At minimum sidebar width check multiline input, long model names and stop during execution. Focus with `/model`, change effort, dismiss with Esc and check attachment and send. Test read-only planning, single and multiple choices, custom replies, plan drafts, queue pause and manual resume. Select, drop, paste and remove safe images or text. Reopening history must omit attachments. Switching devices must isolate chats.
2. Exercise slash commands, search and jump, quoting, copy, branching, single deletion and return to latest. Compare Codex versions with and without model lists and usage events. Verify model, effort and queued snapshots.
3. Simulate timeout, denial, CLI exit and update failure. Filter settings logs by turn. Check copied results exclude inputs, attachments and raw errors. Verify persistence, rotation, canceled deletion and confirmed deletion.

## Authorization lifetime

1. On upgraded peers grant each mode until disconnect. Wait over 90 seconds in one turn before requesting a tool and keep tasks and queues active beyond 15 minutes. Verify continued operation and task-center queuing, read-only denial and individual prompts.
2. End access, revoke trust or emergency stop during execution. Stop this turn and prevent later tasks. Require fresh authorization after automatic reconnect and restart.
3. Test temporary expiry at 15 minutes and idle release at 90 seconds. On older workbench hosts lacking long-lived channels, choose full access until disconnect in automatic mode. Start another task after 15 minutes without reauthorizing. Enforce old per-turn limits and require authorization after disconnect or revocation. Show only temporary access for view, plan and confirmed modes. Older controllers keep timed channels. Verify external MCP expiry remains unchanged.

## In-app updates

1. Use a release build bound to a public repository. Test manual and automatic checks, tray operation, recovery and disabling automation. Restore networking and check the 15-minute retry. Restart after download to verify cache reuse. Reject damaged cache and allow rechecking.
2. Install WantDesk manually over a legacy installation. Verify preserved pairings and ignore the legacy v0.1.2 manifest. Test in-app updates from WantDesk v0.0.1 onward. Verify version, signature, relaunch and backup. On Windows test wizard cancellation and relaunch after installation. Check existing configuration on non-sensitive machines.
3. Active manual, inbound and MCP sessions and pending approvals must block installation. Install after disconnect without restarting first. After public release verify the empty body, two installers, update manifest and anonymous downloads. Check that clients show the version without a notes separator and can update without a notes field.

## Built-in host tools

- Follow [Cua version checks](release.md#bundled-cua-driver) on two machines without global Cua. Check private process, version, toggle and view mode. With same-title windows test targeted reads, confirmation, denial, expiry, single click, plain text fill, password filtering and child exit on stop. Verify driver version after upgrade and legacy foreground tools after disabling.
- Query a missing control on a safe desktop. Expect one reread then a logged screenshot fallback for the selected display only. Suppress screenshots on successful reread and empty later pages.
- Screenshots must preserve input denial in read-only and approval in confirmed mode. Never repeat clicks or input after denial, disconnect, stale controls or screenshot failure. Check macOS permission prompts after revoking Accessibility and Windows recovery without a foreground window. External MCP misses must omit screenshots.
- On updated peers test read-only window listing, paging and diagnostic refusal. No command may follow denial. Exclude new tools from old peers and external MCP.
- In Notepad and TextEdit exercise duplicate names, switched windows, stale tokens, input and filtered verification. Repeated region reads should deduplicate images and refresh tokens.
- Commands must be absent by default. After separate authorization confirm each command on the host even in automatic mode. Check cancellation, timeout, disconnect, output truncation, no-overwrite file creation and content-free activity logs.

## Tailscale across networks

- Put Windows and macOS on home networking and a mobile hotspot. Reverse control direction. Check missing installation, sign-out, stopped service, failures, recovery, copied addresses, ambiguous names and online state. Retest LAN without Tailscale.
- Join one private network. Test default denial, both switches, unknown address rejection, search, manual IP, short names and full MagicDNS. Switch between LAN and Tailscale to verify codes, migration, favorites and conflicting key rejection.
- Test video, input, clipboard, file approval and AI grants both ways. Disable private sharing during pairing and active sessions. Invalidate pending requests, disconnect visitors and preserve LAN access. Cover network recovery, retry cancellation, revocation, emergency stop and switch state after restart.
- When signed in run `cargo test --locked --lib installed_client -- --ignored --nocapture` for local CLI and QUIC destination checks. Record two-peer results separately.

## Control and transfer performance

- Drag across all canvas edges, release outside, change display or app, hand back and disconnect. Check for stuck keys. Test Chinese IME selection, cancellation and Enter for exact commits and small trackpad scroll accumulation.
- Click after ten seconds idle. Check resumed requests, automatic JPEG fidelity, queue and send times. Simulate capture failure and recovery, sleep and display changes. Invalidate stale frames and tokens. Measure P95, FPS, bandwidth and drops separately before evaluating continuous H.264 savings and recovery costs.
- Idle on home for ten minutes. Target at least 90% fewer status requests than the previous roughly 1,200. Verify prompt pairing, discovery, deliberate disconnect and automatic reconnect before the fallback refresh.
- Run `cargo test --locked --lib transfer_baseline -- --ignored --nocapture`. Send 8 MiB per protocol over in-process QUIC loopback. Include encoding, chunk validation, networking and temporary writes. Cancel at completion, excluding dialogs, final sync and WebView. Compare medians across at least three runs. On real machines test new and old combinations both ways, refusal, cancellation, empty files, partial last chunks, integrity errors and disconnect. Verify bytes and cleanup. Target at least 50% higher throughput on the same network.

Intel Mac debug loopback measured 4.10, 3.84 and 4.14 MiB/s for legacy versus 8.38, 7.14 and 8.67 MiB/s for binary windows, about 104% median improvement locally. Concurrent synthetic 1080p JPEG medians were about 168/25 ms for encoding/decoding. Keep independent keyframes and JPEG fallback pending two-device motion, continuous encoding loss recovery and GPU comparisons.

## Automation

- Prepare the [browser runtime](release.md#browser-runtime). Run `npm ci --prefix browser-driver --ignore-scripts` and `npm test --prefix browser-driver`. Check input, sensitive fields, snapshot reuse rejection, iframes, tables, transfers, dedicated profile reuse and stdin closure on local pages.
- Stage Cua and run `cargo test --locked --test automation_benchmark -- --ignored --nocapture`. Record startup P95 across 20 launches. Browser tests report one launch and P95 across 20 reads. Sample startup P95 separately.
- On Intel Mac, Apple Silicon and Windows x64 test legacy negotiation, absent browsers, enterprise denial, popups, dynamic content, tab changes, hostile page instructions, read-only and confirmed modes. Never switch tools after denial. Check transfer origins, paths and collision protection.
- Test scrolling, keys, double-click, right-click, window drag and bounds rejection in same-name and background windows. Revoke, disconnect or stop mid-action. Verify process exit, dedicated profile cleanup and logs free of URLs, content, paths and inputs.
- Separate cold start, read and click measurements from network, approval and model time by platform. Initial P95 targets are Cua startup 1 s and reads 500 ms, browser startup 3 s and reads 300 ms, ordinary clicks 300 ms. Target at least 95% standard task success. Check every run for duplicate writes, focus theft, sensitive leaks and leftover processes.

## Host tasks

1. Run `cargo test --locked`. Check `local_task_roundtrip`, `local_roundtrip_and_conflict`, `plugins_respect_current_grant` and `subscribe_to_file`. Loopback must reject read-only writes, disabled delegation and unknown plugins.
2. Install Codex CLI and run `cargo test --locked --lib codex_tool_handshake -- --ignored`. Verify isolated threads with full and local-only tool sets without sending model tasks.
3. On Windows and macOS hosts launch Calculator, read its title, move, resize, minimize and restore. Stop on duplicate titles or unsupported actions. Omit clipboard actions without authorization.
4. Use same-volume temporary directories for suffix collection, collisions, file events and stop. Test 16 and 17 matches. In the latter case leave one file, retain completed results and skip following steps. Remove test directories.
5. Save a sample plugin while disconnected. Reconnect and verify name and approval details. Enable delegation with signed-in local Codex. Test read-only diagnostics, refusal, takeover and disconnect. Exclude recursive delegation, surviving processes and later writes. Disable delegation and delete the sample.

## Bidirectional file drag

- Cover all four macOS and Windows controller/host combinations with manual input and files enabled. On every display check Retina, Windows scaling, negative origins, desktop background, folder icons, open directories, Explorer tabs, Finder views and ordinary apps. Match prompts to actual directories. Never write to unknown locations.
- Export directly and with the drag button. Test multiple selections, duplicate and Chinese names, empty files, partial chunks and transfers over 90 seconds. Verify source retention, progress, individual approvals, sizes and digests. Check remote internal dragging, ordinary windows crossing boundaries, file panel and AI attachment drops.
- Cover denial, older peers, display switches, handback, Esc, mid-transfer cancellation, disconnect and revocation. Check for stuck keys, unintended moves, temporary files and stale references. Reject links, reparse points, virtual directories and forged references.

## Automatic clipboard

- Test both directions across all four macOS and Windows combinations. Check opt-in, old hosts and old grants, guest and AI denial, unchanged initial contents, repeated copies, Chinese, emoji, multiline text, 65535 and 65536 UTF-8 bytes, non-text and immediate paste. Measure LAN latency against a 500 ms target and check input responsiveness.
- Copy different values concurrently and verify both survive. Resolve manually. Check echo suppression, timeout, blocked stale paste, handback, collapse, switching devices, revocation, disconnect during a poll and reconnect with sync off. Inspect logs for content leakage.
