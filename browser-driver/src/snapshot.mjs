import { randomUUID } from "node:crypto";
import { describe, requireSafe, web } from "./policy.mjs";
const selector =
  "button,a[href],input:not([type=hidden]),textarea,select,[role],[tabindex]";
export async function clear(s) {
  const old = s.snap;
  s.snap = null;
  if (old) await Promise.allSettled(old.items.map((i) => i.handle.dispose()));
}
export async function inspect(s, q) {
  await clear(s);
  const page = s.page,
    items = [],
    rows = [],
    offset = q.offset ?? 0;
  requireSafe(Number.isSafeInteger(offset) && offset >= 0);
  let found = 0,
    more = false;
  outer: for (const frame of page.frames().slice(0, 16)) {
    if (!/^https?:/.test(frame.url())) continue;
    const list = frame.locator(selector);
    const n = Math.min(await list.count(), 500);
    for (let i = 0; i < n; i++) {
      const handle = await list.nth(i).elementHandle({ timeout: 500 });
      const info = await handle.evaluate(describe);
      if (
        !info ||
        (q.role && q.role !== info.role) ||
        !info.name.toLowerCase().includes((q.query || "").toLowerCase()) ||
        found++ < offset
      ) {
        await handle.dispose();
        continue;
      }
      if (rows.length === 16) {
        await handle.dispose();
        more = true;
        break outer;
      }
      rows.push({
        id: String(items.length),
        ...info,
        origin: web(frame.url()).origin,
      });
      items.push({ handle, info, frame, url: frame.url() });
    }
  }
  const token = randomUUID();
  s.snap = { token, page, url: page.url(), at: performance.now(), items };
  return {
    snapshot: token,
    rows,
    nextOffset: more ? offset + rows.length : null,
  };
}
export async function resolve(s, q) {
  const snap = s.snap,
    item = snap?.items.find((_, i) => String(i) === q.id);
  requireSafe(
    item &&
      snap.token === q.snapshot &&
      snap.page === s.page &&
      snap.url === s.page.url() &&
      item.url === item.frame.url() &&
      performance.now() - snap.at < 30000,
    "stale",
  );
  const info = await item.handle.evaluate(describe);
  requireSafe(
    info?.enabled && JSON.stringify(info) === JSON.stringify(item.info),
    "stale",
  );
  return item;
}
