import { Channel, invoke } from "@tauri-apps/api/core";

async function subscribe(refresh: () => void) {
  const events = new Channel<null>();
  events.onmessage = refresh;
  await invoke("subscribe", { events });
}

export function startStatusSync(refresh: () => void, listen = subscribe) {
  // Register first, but never gate the initial snapshot on the channel reply.
  void listen(refresh).catch(() => {
    // Focus and periodic refreshes remain available without notifications.
  });
  refresh();
}
