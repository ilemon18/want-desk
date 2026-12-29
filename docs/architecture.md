# Runtime and protocol

The root Cargo project builds three binaries. The desktop process owns the keys, sharing state and tray inside the signed-in user session. MCP and CLI clients use its local proxy. Exiting closes all connections.

| Owner | Responsibility |
|---|---|
| `src/main.rs`, `frontend/` | Tauri, React, tray, pairing, sessions, input and discovery UI |
| `src/tailscale.rs` | Local CLI detection, private peers and name matching |
| `src/agent.rs` | Discovery, inbound grants, revocation, sessions and input threads |
| `src/wire.rs` | QUIC, mutual authentication and bounded framing |
| `src/platform.rs` | Displays, pixel mapping, input, screenshots and accessibility |
| `src/capture.m`, `src/stream.rs` | ScreenCaptureKit, Core Image JPEG, VideoToolbox and recording permission |
| `src/dxgi.rs` | Windows Desktop Duplication and D3D11 readback |
| `src/ax.js`, `src/uia.ps1` | Fixed System Events and UI Automation queries |
| `src/assistant/desktop.rs` | Host diagnostics, commands, files and control snapshots |
| `src/mcp.rs`, `src/bin/` | MCP stdio, CLI and local proxy |

## Discovery and connections

Show a reload option until the frontend loads and the first status arrives. Request status without waiting for the event subscription to resolve. Start unselected on each process launch. Tray restore keeps the role. Only controllers browse mDNS and initiate sessions. Only receivers advertise `_netpilot._udp.local.` and accept connections while sharing. Role changes advance the session epoch, invalidate pending grants and retries, close sessions and disable private sharing. Preserve device records and grants. Never restore sharing flags from disk.

Receiver selection requests LAN sharing. On macOS require screen recording before advertising or admitting peers. Without accessibility, limit effective grants to viewing without overwriting saved privileges. Recheck on focus, status refresh and grant commit. Explicit stop cancels the sharing request until restarted.

The collapsible sidebar's plus button focuses the address bar. Enter connects. The footer shows local addresses and the role switch. Search LAN, private network, saved devices and favorites by saved name, advertised name or IP.

Refresh rebuilds mDNS and clears transient results while preserving pairings, grants and sessions. The scanning indicator lasts three seconds. Every five seconds discovery rereads private and link-local IPv4 addresses, including possible VPN and virtual adapters. Home and sharing views deduplicate addresses. A discovery failure clears transient results and retries after ten seconds. Accept only UDP port 47931, excluding self and local addresses. Resolution replaces a service's addresses and removal clears them. Merge cards by IP. Advertisements do not guarantee reachability. Forgetting a device leaves active advertisements visible.

After inbound approval show the peer IP on the receiver page. Show a saved name only on a public-key match. Label actual control or view access, mark standalone AI separately and always show guests as viewers. Clear on disconnect or sharing stop.

LAN accepts private, link-local or local IPv4 peers. Tailscale reads `tailscale status --json` with a three-second timeout every 30 seconds in the background and about every five seconds in settings, on the private network page or while private sharing is enabled. Keep discovery in memory and use normal device storage after connection. Require running status and a listed `100.64.0.0/10` peer. Match HostName, DNSName or its first label. Require IP for ambiguous names. Inbound connections must also match the local Tailscale destination and both sharing switches. Recheck after handshake and when committing authorization. Disabling private sharing invalidates pending requests and disconnects private visitors. Global sharing off and emergency stop also disable private sharing. Address filtering never replaces authentication.

## Identity and framing

IP and broadcast names carry no identity. QUIC disables active migration and uses ephemeral self-signed TLS certificates without public CA verification. Both ends sign this TLS exporter and role byte with Ed25519. Exchange 32-byte public keys and 64-byte signatures on the first bidirectional stream. Dispatch no desktop request after failed verification. Compare the first five exporter bytes manually on first contact, then check the pinned key. For a known key at a new unsaved IP, both parties compare codes again. Controller confirmation migrates alias, favorite and device MCP permission. Reject replacement of an address bound to another key. The protocol has had no independent security audit.

Each RPC owns a bidirectional stream. Each direction sends a four-byte big-endian JSON length, UTF-8 JSON header and optional binary payload ending with FIN. Headers are limited to 1 MiB and response bodies to 32 MiB. Ordinary requests carry no binary body. See the negotiated transfer exception below. The first `open` establishes role and grants. Human and built-in AI requests use separate ordered queues and input threads. Pull video on demand and deduplicate still frames by digest. Large frames can delay input. Screenshots include full pixel dimensions. Map commands to logical display coordinates plus virtual desktop origin. Reject pointer actions after geometry changes or token age over 30 seconds.

## Trust boundaries

- Store separate random identity and proxy seeds in the OS credential store. Keep devices, keys and permissions in local user data at `NetPilot/devices.json`. Retain only 200 recent connection events in memory. Omit screenshots, input and clipboard contents from logs.
- Bind the local proxy only to `127.0.0.1` UDP 47932. Both sides prove possession of the IPC seed. Allowlist MCP tools. Fixed bundled accessibility scripts take element names through environment variables. Peers cannot upload scripts.
- AI access starts off. Grant viewing, writing and unattended writing separately. External MCP and temporary built-in grants last about 15 minutes and release after 90 seconds without tool requests. When both ends support connection access, built-in authorization until disconnect removes both timers for this in-memory connection. Each screenshot rotates the AI pointer token. Tokens cannot detect semantic page changes.
- Commands default off and always require individual confirmation. Automatic operation waives desktop write prompts only. Commands inherit app privileges, can access user files independently of transfer grants and have no directory isolation or automatic elevation. Timeout or disconnect attempts to kill the direct child. Check for surviving processes and file effects before continuing.
- Human input and unattended AI can operate user applications including terminals and approval dialogs. Trust only known devices and their software. Device identity cannot prove a human is operating it. Strict confirmation covers AI channel writes only. Screens may expose sensitive apps. There is no application sandbox, automatic sensitive-region redaction or protection from hostile local programs.
- Enable only on trusted private networks. Avoid port forwarding. Private addresses cannot distinguish VPNs from physical LANs. Review permissions, dependency licenses and signing before distribution.

## Workbench

Both packages share Tauri, React, the updater and external MCP configuration. Manual clipboard actions require `clip` after takeover. Older peers keep manual actions. Automatic text exchange requires the host's `clipboard_sync` capability, explicit `clip_sync`, `clip` and `control` grants and controller opt-in during human takeover. Reject guests and AI. Legacy grants default off. The UI stops polling on handback and resets on unmount. A new run snapshots OS counters without copying prior contents.

Serialize `clipboard_sync` exchanges by run ID and sequence, polling 250 ms after completion and flushing before paste shortcuts. Send changed UTF-8 text below 65536 bytes only. Track post-write counters to suppress echoes. On simultaneous changes accept matching digests only. Stop on conflicts, unsupported changes or errors and block paste shortcuts until reset. Manual transfer disables sync. Never log clipboard data.

Connections start collapsed. Expand to pull JPEG or experimental H.264 via binary IPC to Canvas. Keep one waiting frame during decode. Collapse or device switch sends `pause_video` to release capture. Measure FPS by Canvas submissions over elapsed time and bandwidth by frame payload and metadata only.

An `open` response with `workbench=1` supports separate AI requests, ping and pause. Older controllers can connect. The workbench requires a host upgrade for older hosts. Manual sessions ping every 35 seconds. Allow two concurrent low-priority QUIC video responses. Manual capture runs in a blocking task with one active job and one replaceable pending request. Display switch or pause discards stale results and releases input. Wait for old capture to exit before starting another job. Report capture time, maximum input queue delay between frames and last QUIC send duration in milliseconds.

After takeover, clicking the image focuses keyboard input. Submit IME text on composition end. Capture pointers on press, coalesce movement per render cycle and serialize press, movement and release. Clamp edges to display pixels and retain fractional scroll steps. On blur, cancellation, handback or unmount clear pending input and request release. The host checks permission, coordinate token and display geometry.

The tray event loop removes closed connections and selects retryable timeouts. Coalesce grant, discovery, update and connection changes for about 150 ms before notifying the frontend. Sync on focus and every 15 seconds when idle. Wake separately for the nearest retry deadline.

### AI turns

Use one random `assistant` ID across `begin`, tools and `stop` per turn. The host checks AI grants, allowed tools and write approval. Each queue owns its display selection, screenshot tokens and expiry. Stop drops pending tools and approvals for the turn. Close the connection if stop acknowledgement fails. OS actions already submitted cannot be rolled back. Emergency stop disables sharing and closes all sessions.

New hosts advertise `connection_access` in `open` on AI-enabled non-guest manual connections. For access until disconnect, send the flag on every `begin` and wait for positive acknowledgement before starting the model. Older controllers default to timed access. On workbench hosts lacking this flag, a non-guest pairing with view, write and unattended write can remember automatic access locally for this connection. Use timed turns without requesting persistent access or automatically retrying timeouts.

Hosts advertise `turn_permissions` in `open`. A `begin` can narrow the original grant to `read`, `confirm` or `auto` without modifying pairing. Filter read-only tools at registration and validate again at invocation. Switching from unattended to confirmed writes requires host acknowledgement before model startup. Keep pending chat messages separate from the [remote tool queue](mcp.md#workbench-permissions-and-queues).

## Recovery and transfers

Retry only auto-accepted non-guest manual sessions after QUIC timeouts. Back off for 1, 2, 4 and 8 seconds and continue only for timeouts. Sidebar cancellation stops retries and manual reconnection replaces pending waits. Check the device record, key and stop generation. Never retry deliberate disconnect, revocation or identity mismatch. Restore neither takeover, queues nor AI grants. Keep quality and display index per device within the window.

Changing or revoking durable grants disconnects the corresponding visitor. Stale pairing approvals cannot overwrite changed permissions. Guests have session-only viewing without adding or replacing host grants. Controllers still record the key. Diagnostics include adapter address count, discovery, display count, Codex version and macOS permissions. Local IPv4 wake broadcasts on UDP 9 cannot guarantee wakeup.

### Files

`src/transfer.rs` requires manual `open` with `files` and a matching host grant. Serialize each direction independently. Confirm each file, limit it to 8 GiB and each chunk to 256 KiB, and verify SHA-256 and total length. When the receiver returns `binary=1` on `offer`, send up to four chunks per independent bidirectional QUIC stream with ordered digests in the JSON header followed by raw data. Read according to remaining length, verify and asynchronously write each chunk, then acknowledge the window. Prefetch at most the next window. Older receivers without the flag get individual Base64 JSON chunks. New receivers accept legacy senders.

Reject paths and control characters. Panel transfers use randomized prefixes in `WantDesk` under Downloads. Write a `.part`, hard-link the completed file without overwriting and remove the temporary file. Hard-link support is required. Cancel, failure, disconnect or 90 seconds idle releases unfinished files. Crashes can leave partials. No directory browsing, automatic opening or resume.

### Canvas drag and drop

Require manual `control` and `files` plus host `file_drag`. `src/drag.rs` keeps one source set and destination directory per connection. Reject unauthorized or reverse control requests, stale display tokens, symlinks and Windows reparse points. Resolve Finder elements with accessibility in `src/drag.m` and Explorer views with UI Automation in `src/drag.cpp`. Reject uncertain targets and peer-supplied absolute paths. `drop_probe` returns a directory name and short-lived reference. For `offer` with `targetId`, confirm the directory on the host, stage in that directory and append a number on collision at commit. Panel transfers without references keep the default path.

`drag_probe` resolves screen coordinates to at most 64 regular file names, sizes and temporary references. `drag_prepare` pins export state. macOS file promises and Windows OLE virtual streams use `drag_fetch` by offset with verified chunks up to 1 MiB. Require host approval before each file's first read. The controller chooses the destination through native drop. `drag_cancel` releases source references. Expire after 90 seconds idle and reject stale references after switching displays or pausing video. Copy only, without recursive directories. Controllers can manipulate visible prompts during sharing.

### Adaptive video

Consider RTT, smoothed request duration, throughput changes, decode and draw cost and replaced pending frames. Cool down for two samples after switching tiers. When idle, hold the tier, request less often and raise automatic JPEG fidelity. Resume polling on input. Native capture reuses cached frames when unchanged and software screenshots deduplicate by digest. On macOS native failure use screenshots and retry after 1, 2, 4 and then every 8 seconds. Reinitialize after parameter changes or gaps over 10 seconds. Retry request errors up to three times or reload manually. Optional macOS VideoToolbox independent H.264 keyframes use WebCodecs decoding. Hide the choice without a decoder API and fall back to JPEG on codec failure. Independent frames preserve pull and stale-frame dropping. Bandwidth gains require measurement.

## Local diagnostics

Write fixed event names, OS, version, Unix time, process ID, turn, duration and categorized errors to `NetPilot/diagnostics.jsonl`. Rotate near 512 KiB with one `diagnostics.previous`. Settings show the path and support filtering the last 1,000 entries, copying results and confirming deletion of both files. Connection history stays in memory. Logs remain local.

Match reply trace numbers within a process and check time and PID across restarts. Follow `agent.begin`, `codex.ready`, `tool.*` and `agent.end`. Separate transport, authentication and pairing failures. Exclude raw exceptions, stderr contents, addresses, keys, model input and output, screenshots, filenames and clipboard. Use `other` for unknown errors. Classify only Codex stderr fragments containing `error`, recording at most three per child.

## Automation and delegation

Register tools from the `begin` acknowledgement. The model selects tools, the controller validates parameters and mode, and the host independently checks switches, device grants and action class. Prefer Playwright for web and Cua for desktop windows. Native foreground reads retain visual recovery. Browser and Cua never silently switch to foreground coordinates. See [tool contracts](mcp.md).

Start the host browser on first use per turn. A Node child uses private stdio JSON-RPC, an isolated profile and debugging pipe. On stop, revocation or disconnect close stdin, allow three seconds for browser cleanup and then kill the worker. Check for surviving browsers after crashes. Automation uses host networking and dedicated session rights. Field detection and screenshot masking cannot guarantee privacy.

Derive capabilities from the narrowed `Grant`. Register by version and mode and recheck on the host before execution. Change plugins only without inbound connections. Advertise only permitted names. Tasks and plugins share an executor and cancel on stop, disconnect or manual takeover. Release listeners per step. Submitted OS actions may finish. See [host tasks](mcp.md#host-local-tasks).

Local delegation defaults off. Require host approval of the goal and model use. A temporary app-server gets only local task tools and cannot delegate again. Confirm each step group on the host. The local model receives results and the controller gets the report. Delegation RPCs allow 235 seconds and other requests 65 seconds.
