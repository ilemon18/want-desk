import { copyFile, constants, stat } from "node:fs/promises";
import { isAbsolute } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { requireSafe, web } from "./policy.mjs";
import { clear, inspect, resolve } from "./snapshot.mjs";
import { select } from "./session.mjs";
const result = (type, matched) => ({
  status: matched ? "verified" : "unknown",
  verification: { type, matched },
});
export async function run(s, q) {
  const p = s.page,
    op = q.op.slice(8);
  if (op === "tabs")
    return {
      tabs: [...s.tabs].slice(0, 32).map(([id, t]) => ({
        id,
        active: t === p,
        origin: /^https?:/.test(t.url()) ? web(t.url()).origin : "blank",
      })),
    };
  if (op === "select_tab") {
    await select(s, q.tab);
    return result("selected", true);
  }
  if (op === "open") {
    const url = web(q.url);
    await clear(s);
    const next = await s.ctx.newPage();
    s.page = next;
    const response = await next.goto(url.href, {
      waitUntil: "domcontentloaded",
      timeout: 10000,
    });
    return result(
      "loaded",
      !!response?.ok() && web(next.url()).origin === url.origin,
    );
  }
  requireSafe(p && !p.isClosed(), "stale");
  if (op === "close") {
    await clear(s);
    await p.close();
    s.page = s.ctx.pages()[0];
    return result("closed", p.isClosed());
  }
  web(p.url());
  if (op === "inspect" || op === "find") return inspect(s, q);
  if (op === "wait") {
    for (let i = 0; i < 8; i++) {
      const r = await inspect(s, q);
      if (r.rows.length) return { ...r, ...result("element_visible", true) };
      await sleep(200);
    }
    return result("element_visible", false);
  }
  if (op === "extract")
    return p.evaluate(() => ({
      text: document.body.innerText.slice(0, 2400),
      tables: Array.from(document.querySelectorAll("tr"))
        .slice(0, 20)
        .map((r) =>
          Array.from(r.cells)
            .slice(0, 8)
            .map((c) => c.innerText.slice(0, 60)),
        ),
    }));
  if (op === "screenshot")
    return {
      image: (
        await p.screenshot({
          mask: p
            .frames()
            .map((frame) => frame.locator("input,textarea,[contenteditable]")),
        })
      ).toString("base64"),
    };
  if (op === "back") {
    await clear(s);
    const url = p.url();
    await p.goBack({ waitUntil: "domcontentloaded" });
    return result("url_changed", url !== p.url());
  }
  const { handle: h, info, frame } = await resolve(s, q);
  try {
    const before = p.url();
    const expect = q.expect && p.getByText(q.expect, { exact: true }).first();
    if (expect) requireSafe(!(await expect.isVisible()));
    switch (op) {
      case "fill":
        requireSafe(
          info.editable && typeof q.text === "string" && q.text.length <= 4096,
        );
        await h.fill(q.text);
        return result("value", (await h.inputValue()) === q.text);
      case "check":
        requireSafe(
          info.type === "checkbox" && ["true", "false"].includes(q.checked),
        );
        await h.setChecked(q.checked === "true");
        return result(
          "checked",
          (await h.isChecked()) === (q.checked === "true"),
        );
      case "select":
        requireSafe(info.tag === "select" && typeof q.value === "string");
        await h.selectOption({ value: q.value });
        return result("option", (await h.inputValue()) === q.value);
      case "scroll":
        requireSafe(["up", "down"].includes(q.direction));
        return result(
          "scroll",
          await h.evaluate((el, d) => {
            const box =
              el.scrollHeight > el.clientHeight
                ? el
                : document.scrollingElement;
            const y = box.scrollTop;
            box.scrollBy({ top: d === "up" ? -500 : 500, behavior: "instant" });
            return box.scrollTop !== y;
          }, q.direction),
        );
      case "press":
        requireSafe(
          ["Enter", "Tab", "Escape", "ArrowDown", "ArrowUp", "Space"].includes(
            q.key,
          ),
        );
        await h.press(q.key);
        break;
      case "click":
        requireSafe(info.type !== "file");
        await h.click();
        break;
      case "upload":
        requireSafe(
          info.type === "file" &&
            isAbsolute(q.path) &&
            (await stat(q.path)).isFile() &&
            web(frame.url()).origin === q.origin,
        );
        await h.setInputFiles(q.path);
        return result(
          "file_attached",
          await h.evaluate((el) => el.files.length === 1),
        );
      case "download": {
        requireSafe(isAbsolute(q.path) && web(frame.url()).origin === q.origin);
        const [d] = await Promise.all([
          p.waitForEvent("download", { timeout: 10000 }),
          h.click(),
        ]);
        await copyFile(await d.path(), q.path, constants.COPYFILE_EXCL);
        return result("file_created", true);
      }
      default:
        requireSafe(false);
    }
    if (!expect && before !== p.url()) {
      web(p.url());
      return result("url_changed", true);
    }
    if (expect)
      await expect.waitFor({ state: "visible", timeout: 2000 }).catch(() => {});
    return result("element_visible", !!expect && (await expect.isVisible()));
  } finally {
    await clear(s);
  }
}
