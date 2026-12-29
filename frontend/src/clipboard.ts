export function pasteShortcut(key: string, keys: string[]) {
  return (
    (key.toLowerCase() === "v" &&
      keys.some((k) => k === "primary" || k === "ctrl" || k === "meta")) ||
    (key === "Insert" && keys.includes("shift"))
  );
}

// A paste always samples again after any already-running poll.
export function clipboardSync(
  exchange: (start: boolean) => Promise<boolean>,
  cancel: () => void,
  fail: (error: string) => void,
  delay = 250,
) {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout>;
  let pending = Promise.resolve();
  function stop() {
    if (stopped) return;
    stopped = true;
    clearTimeout(timer);
    cancel();
  }
  function poll(start = false, paste = false): Promise<boolean> {
    clearTimeout(timer);
    const result = pending.then(async () => {
      if (stopped) return false;
      try {
        const current = await exchange(start);
        if (paste && !current) throw "剪贴板已变化，请重新同步";
        if (stopped) return false;
        clearTimeout(timer);
        timer = setTimeout(() => void poll(), delay);
        return true;
      } catch (error) {
        if (!stopped) {
          stop();
          fail(String(error));
        }
        return false;
      }
    });
    pending = result.then(() => {});
    return result;
  }
  void poll(true);
  return { stop, flush: () => poll(false, true) };
}
