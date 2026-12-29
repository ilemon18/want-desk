import test from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { once } from "node:events";
import { start } from "../src/session.mjs";
import { run } from "../src/actions.mjs";
import { web } from "../src/policy.mjs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { resolve } from "node:path";
test("only ordinary web URLs", () => {
  for (const url of [
    "file:///tmp/test",
    "javascript:alert(1)",
    "https://x:y@test/",
    "chrome://settings",
  ])
    assert.throws(() => web(url));
});
test("dedicated browser tasks", async (t) => {
  const server = createServer((req, res) => {
    if (req.url === "/download") {
      res.setHeader("Content-Disposition", "attachment; filename=test.txt");
      res.end("sample");
      return;
    }
    res.setHeader("Content-Type", "text/html; charset=utf-8");
    res.end(
      req.url === "/frame"
        ? "<button>nested</button>"
        : `<input placeholder="Search"><input type=password value="secret"><input autocomplete="one-time-code"><input name=cc-number>
 <input type=checkbox><select><option value="ok">A</option></select>
 <button onclick="this.remove();document.body.insertAdjacentHTML('beforeend','<div>done</div>')">Save</button>
 <a href="/download">Download</a><input type=file><iframe src="/frame"></iframe><table><tr><td>row</td></tr></table>`,
    );
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => server.close());
  const url = "http://127.0.0.1:" + server.address().port;
  const tmp = await mkdtemp(resolve("fixture-"));
  t.after(() => rm(tmp, { recursive: true, force: true }));
  const before = performance.now();
  const session = await start({
    headless: true,
    channel: process.platform === "win32" ? "msedge" : "chrome",
  });
  t.after(() => session.ctx.close());
  t.diagnostic("startup ms " + Math.round(performance.now() - before));
  const call = (name, q = {}) => run(session, { op: "browser_" + name, ...q });
  await call("open", { url });
  await session.page.waitForLoadState();
  const samples = [];
  for (let i = 0; i < 20; i++) {
    const at = performance.now();
    const page = await call("inspect");
    samples.push(performance.now() - at);
    assert.equal(page.rows.length, 7);
    assert.ok(!JSON.stringify(page).includes("secret"));
  }
  t.diagnostic(
    "inspect p95 ms " + Math.round(samples.sort((a, b) => a - b)[18]),
  );
  const target = async (role) => {
    const { snapshot, rows } = await call("inspect", { role });
    return { snapshot, id: rows[0].id };
  };
  const fill = { ...(await target("textbox")), text: "test" };
  assert.equal((await call("fill", fill)).status, "verified");
  await assert.rejects(call("fill", fill), /stale/);
  await call("check", { ...(await target("checkbox")), checked: "true" });
  await call("select", { ...(await target("combobox")), value: "ok" });
  assert.equal(
    (await call("click", { ...(await target("button")), expect: "done" }))
      .status,
    "verified",
  );
  assert.equal((await call("extract")).tables[0][0], "row");
  assert.equal((await call("find", { query: "nested" })).rows.length, 1);
  const path = resolve(tmp, "out.txt");
  await call("download", { ...(await target("link")), origin: url, path });
  assert.equal(await readFile(path, "utf8"), "sample");
  await call("upload", { ...(await target("file")), origin: url, path });
  assert.ok((await call("screenshot")).image.length > 0);
  assert.ok((await call("tabs")).tabs.length >= 2);
  await call("close");
});

import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
test(
  "JSON-RPC worker closes on stdin EOF and reopens dedicated profile",
  { timeout: 45000 },
  async (t) => {
    const profile = await mkdtemp(resolve("profile-"));
    t.after(() => rm(profile, { recursive: true, force: true }));
    const server = createServer((req, res) => {
      res.setHeader("Content-Type", "text/html");
      res.end(
        '<button onclick="this.textContent=\'After\'">Before</button><script>document.body.append(localStorage.test||"first");localStorage.test="persisted"</script>',
      );
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    t.after(() => server.close());
    for (const expected of ["first", "persisted"]) {
      const child = spawn(
        process.execPath,
        [fileURLToPath(new URL("../src/index.mjs", import.meta.url))],
        { stdio: ["pipe", "pipe", "inherit"] },
      );
      t.after(() => {
        if (child.exitCode === null) child.kill();
      });
      const exit = once(child, "exit");
      const lines = createInterface({ input: child.stdout })[
        Symbol.asyncIterator
      ]();
      let seq = 0;
      async function request(method, params) {
        child.stdin.write(
          JSON.stringify({ jsonrpc: "2.0", id: ++seq, method, params }) + "\n",
        );
        const reply = JSON.parse((await lines.next()).value);
        assert.equal(reply.id, seq);
        assert.equal(reply.error, undefined);
        return reply.result;
      }
      await request("start", {
        headless: true,
        channel: process.platform === "win32" ? "msedge" : "chrome",
        profile,
      });
      const q = {
        op: "browser_open",
        url: "http://127.0.0.1:" + server.address().port,
      };
      await request("preview", q);
      await request("run", q);
      assert.ok(
        (await request("run", { op: "browser_extract" })).text.includes(
          expected,
        ),
      );
      const page = await request("run", {
        op: "browser_wait",
        query: "Before",
      });
      const click = {
        op: "browser_click",
        id: "0",
        snapshot: page.snapshot,
        expect: "After",
      };
      assert.equal((await request("preview", click)).control.name, "Before");
      assert.equal((await request("run", click)).status, "verified");
      child.stdin.end();
      assert.equal((await exit)[0], 0);
    }
  },
);
