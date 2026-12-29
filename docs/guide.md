# WantDesk user guide

WantDesk is an experimental remote desktop app written in Rust for personal use over a local network or Tailscale. Install the same app on both computers. The desktop app includes the Agent and must stay running. It supports interactive desktops where a user is signed in and the screen is unlocked. Start on a trusted network with no sensitive information on the desktop.

The **host** is the computer you want to access. The **controller** is the computer you use to operate it. This guide gives English translations of the Chinese interface labels.

## Connect Windows and macOS computers

1. Download the release asset for each computer. Filenames begin with `wantdesk-`. On macOS, open the DMG, drag WantDesk.app into Applications, eject the disk image and launch WantDesk from Applications. Local Mac builds currently use ad hoc signing. On Windows, run the EXE installer. WantDesk requires WebView2.
2. On the host, choose **Allow remote control**. WantDesk prepares sharing automatically. On macOS, follow the prompt to grant Screen Recording access. WantDesk checks again when you return. Screen Recording alone allows viewing. To control the keyboard and mouse, grant Accessibility access and reconnect. Quit and reopen WantDesk if macOS asks you to. On Windows, allow firewall access on private networks only. Both computers need UDP port 47931. Automatic discovery also requires mDNS.
3. On the controller, choose **Control another computer** to open **LAN scan**. Search nearby, saved and favorite devices by name or IP address. Click **+** in the sidebar to focus the address field, enter a name or IP address and press Enter. Use the refresh button to the left of the field to scan again. If the network blocks mDNS, enter the LAN IPv4 address shown on the host's home screen.
4. On the first connection, compare the 10-digit hexadecimal codes on both computers within 55 seconds. Verify who initiated the connection before accepting. Grant keyboard and mouse control, clipboard access, automatic acceptance and AI access only as needed.
5. Expand the remote display, which starts collapsed, and take control to use the keyboard and mouse. Mac Command shortcuts map to Windows Ctrl by default. Select **Raw keys** to preserve Meta.

### Share clipboard text

With text clipboard access, use **Send clipboard** to copy local text to the host or **Receive clipboard** to replace your local clipboard with the host's text.

For automatic sync, upgrade both computers. On the host, grant **Manual keyboard and mouse control**, **Text clipboard** and **Allow automatic two-way sync**. Reconnect, take control, select **Clipboard sync** and confirm. Only newly copied plain text under 64 KiB syncs. Each computer keeps its initial clipboard contents until you copy something new.

**Turn off sync before copying passwords or other sensitive information.** Sync can continue while you use another app. Handing back control pauses sync. Taking control again starts with newly copied text. After collapsing the display, switching devices or reconnecting, turn sync back on manually.

If sync fails, WantDesk blocks remote paste shortcuts. If both computers copied different text, choose **Send clipboard** to keep the local version or **Receive clipboard** to keep the remote version. Either manual action turns off sync. Once the issue is resolved, turn sync back on and copy the text again.

### Switch devices or stop sharing

Use the sidebar to switch devices or return to the scan. Favorites appear first, followed by other saved devices in order of most recent connection. Each host accepts one visitor at a time.

Press **Ctrl + Shift + F12** or choose **Stop all connections** to disconnect sessions and disable sharing and AI access. If the shortcut fails to register, use the app or tray menu. When the tray is available, closing the window hides WantDesk. Choose **Quit** in the tray to exit.

On the host, revoke persistent trust in **Settings**. Removing a device on the controller disconnects it and clears the local pairing record. Revoke the corresponding permissions separately on the host.

Choose a role at each launch. Restoring the window from the tray preserves your role. **Switch mode** appears at the bottom of the controller's scan page and at the top right of the host page. Switching disconnects sessions and stops related tasks while preserving pairings and persistent permissions. A computer can act in only one role at a time. The host can disconnect a visitor individually or choose **Stop sharing** to stop accepting connections.

## Work with multiple devices

- **Permissions.** Edit a paired device under **Settings → Sharing settings** and reconnect after saving. During pairing, guests can receive view-only access for the current session.
- **File transfers.** Upgrade both computers and grant file transfer access. Select files in **File transfer** in the workbench or in the host's sharing settings. The recipient approves each file. WantDesk saves accepted files in `Downloads/WantDesk`.
- **Drag files to the host.** Upgrade both computers and grant manual control and two-way file transfers. Take control and drag regular files onto the remote desktop, an open folder or a folder icon. Check the destination prompt and approve each file on the host. WantDesk adds a number to duplicate names. If it cannot identify the destination, use **File transfer**.
- **Drag files from the host.** Drag files from Finder or File Explorer out of the remote display onto a local desktop or folder. If that fails, click the remote file and drag the **Drag out** button. The host approves each copy and keeps the original. Press Esc to cancel a drag or choose **Cancel** during a transfer. You can select up to 64 regular files. On macOS, grant Accessibility access and access to the relevant folders.
- **Reconnect.** After a timeout, WantDesk tries to reconnect up to four times for devices with automatic acceptance. Take control and authorize the Agent again. If the address changes, connect to the new IP and verify the device identity to migrate its record.
- **Diagnose or wake a computer.** Check the local environment under **Settings → Connection diagnostics**. In **My devices**, enter the MAC address of a network adapter with Wake-on-LAN enabled to send a wake request.
- **Schedule tasks.** Enable the Agent on each device. Open **Task Center** in the sidebar, select devices and enter a read-only task. Queue it immediately or schedule it for later. Expand a queued or past task under a device to see details.

## Authorize AI access

Choose **Full access until disconnect** to avoid renewing authorization every 15 minutes during the same connection. Older hosts still impose a per-turn time limit. Upgrade both computers for longer tasks.

For automatic operation, grant the device AI viewing, AI writing and writing without confirmation in the host's sharing settings. Reconnect and choose **Automatic operation** in the workbench. If you prefer viewing only or confirming each action, select the corresponding mode and authorize it until disconnect. Choose **End authorization** at any time to stop. Reconnecting requires fresh authorization.

With an updated host, follow the [built-in Codex instructions](mcp.md#built-in-codex) to authorize the Agent and submit tasks in the right pane. For external MCP access, first pair manually and disconnect. Allow the target under **Settings → My devices**, then enable MCP under **AI access** and copy the configuration. Use trusted clients only. See the [MCP guide](mcp.md).

## Upgrade from an earlier app

WantDesk versioning starts at 0.0.1. When migrating from Desk-On-LAN or NetPilot, disable launch at login in the old app, quit it and install WantDesk manually. Existing device pairings carry over. Re-enable launch at login in WantDesk if needed.

For external MCP, copy the configuration from **Settings → AI access** and replace the old entry. New transfers go to `Downloads/WantDesk`. Existing files stay in their original folders. Replace `dol` with `wantdesk-cli` in command-line scripts.

## Connect over Tailscale

1. Upgrade WantDesk on both computers, install [Tailscale](https://tailscale.com/download), sign in to the same private network and complete device approval. Keep both Tailscale clients running.
2. On the host, check that sharing is on. Under **Settings → Private network**, enable **Allow connections to this computer over Tailscale**. Enable it again after stopping sharing or restarting.
3. On the controller, select a device under **Private network** or enter the name copied from the host, its full MagicDNS name or its Tailscale IPv4 address. Use the IP address to distinguish duplicate names. Online status reflects Tailscale connectivity only. Compare verification codes on first connection and after address changes. If the identity looks wrong, stop and verify the device.
4. If WantDesk cannot detect Tailscale, check that the local CLI is available, run `tailscale status --json` and select **Check again**. If the peer is missing, check the signed-in network and device visibility. For timeouts, check both devices' online status, sharing settings, Tailscale access rules and firewall access to UDP port 47931 on private networks. Public port forwarding is unnecessary. WantDesk supports standard Tailscale IPv4 addresses only. IPv6 and subnet routes are unsupported.
5. Turning off private network access disconnects incoming Tailscale sessions while keeping LAN sharing available. After turning off sharing or using emergency stop, manually re-enable both switches.

## Let the Agent use a browser

1. Upgrade both computers and install Chrome or Edge on the host. Disconnect, open **Settings → Browser automation** on the host and allow a separate browser. Automatic selection prefers Edge on Windows and Chrome on macOS.
2. Grant **AI viewing** and **AI browser** only to trusted devices. Opening URLs and filling forms also require **AI writing**. Start with confirmation for each action on a page without sensitive information.
3. Each turn uses a temporary session by default. To stay signed in, enable the visible window and persistent browser profile on the host, then sign in manually in the dedicated window. All authorized devices can use that profile. To delete its data, disconnect and clear it in Settings. Turning off persistence leaves the data in place.

The model may receive page text and screenshots. Never ask the Agent to enter passwords, verification codes or payment details. If the action log says **Result needs verification**, check the target app before trying again to avoid duplicate submissions.

## Run tasks on the host

Upgrade both computers and enable the built-in Agent in the workbench. Try asking, “List the target computer's system information and the processes using the most resources.” The host displays the proposed steps and asks for approval before sending results to the model. Read-only mode can inspect the system, processes and windows.

### Organize files

Enable AI writing and two-way file transfers. Create two test folders on the same volume. Replace the paths in this example with actual absolute paths on the host.

> Move files ending in .pdf from /Users/me/Inbox to /Users/me/Sorted on the target computer. Skip duplicate names and report each result.

Check the source, destination and extension before approving. Each operation handles up to 16 matching files. If more files may remain when it reaches the limit, WantDesk pauses subsequent operations. Check the remaining files first. Stopping leaves completed moves in place. Use the report to move files back if needed.

### Export a web table

Enable browser automation, AI browser access, AI writing and two-way file transfers. Ask the Agent to extract the first small table on a page and save it to a new Excel file on the host. Provide the URL and the full `.xlsx` path. Verify the rows and columns in the preview. The export preserves text without executing formulas.

### Use local plugins or delegate tasks

Disconnect and open **Settings → Local Agent** on the host.

- **Local plugins.** Expand **Local plugins**, select **Add example**, then **Save plugins**. Reconnect in a mode that allows writes and ask the Agent to run the sample system overview plugin using its name from the editor. Plugins contain fixed steps in JSON and are stored in the current user's device configuration. Never save passwords. To remove a plugin, delete its key and save again.
- **Delegation.** To let the host decide what to do next, install Codex on the host, sign in and enable **Accept AI tasks delegated by authorized devices**. Reconnect and explicitly ask, “Delegate this to the host Agent. Check the system and processes and summarize the results.” The host asks for approval of the goal and then each group of actions. It uses its own model account and returns results to the controller and its model. To stop accepting new delegations, disconnect and turn off the option.
