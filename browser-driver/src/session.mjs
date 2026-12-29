import { chromium } from "playwright-core";
import { randomUUID } from "node:crypto";
import { clear } from "./snapshot.mjs";
import { web, requireSafe } from "./policy.mjs";
export async function start({ channel, headless, profile }) {
  const ctx = await chromium.launchPersistentContext(profile || "", {
    channel,
    ignoreDefaultArgs: ["--password-store=basic", "--use-mock-keychain"],
    headless,
    chromiumSandbox: true,
    timeout: 12000,
    serviceWorkers: "block",
    acceptDownloads: true,
  });
  ctx.setDefaultTimeout(3500);
  await ctx.route("**/*", (route) => {
    try {
      web(route.request().url());
    } catch {
      return route.abort();
    }
    return route.continue();
  });
  const tabs = new Map();
  function register(p) {
    const id = randomUUID();
    tabs.set(id, p);
    p.on("close", () => tabs.delete(id));
    p.on("dialog", (d) => d.dismiss().catch(() => {}));
  }
  ctx.on("page", register);
  ctx.pages().forEach(register);
  return { ctx, tabs, page: ctx.pages()[0] };
}
export async function select(s, id) {
  const p = s.tabs.get(id);
  requireSafe(p, "stale");
  await clear(s);
  s.page = p;
}
