import { test } from "node:test";
import assert from "node:assert/strict";
import { availableModes, move, nextJob, restrict } from "../src/queueLogic.ts";

const jobs = ["read", "auto", "confirm"].map((mode, key) => ({
  key,
  mode,
  question: "任务" + key,
  model: "model-" + key,
}));
test("the permission menu respects the host grant and older peers", () => {
  assert.deepEqual(availableModes({ write: true }, true), []);
  assert.deepEqual(availableModes({ ai: true }, true), ["read"]);
  const grant = { ai: true, write: true };
  assert.deepEqual(availableModes(grant, false), ["read", "confirm"]);
  grant.unattended_write = true;
  assert.deepEqual(availableModes(grant, false), ["read", "auto"]);
  assert.deepEqual(availableModes(grant, true), ["read", "confirm", "auto"]);
});
test("queue reorder preserves model and cannot elevate a pending job", () => {
  const changed = move(restrict(jobs, "confirm"), 1, 0);
  assert.deepEqual(changed[0], { ...jobs[1], mode: "confirm" });
  assert.deepEqual(restrict(changed, "auto"), changed);
  assert.ok(restrict(changed, "read").every((x) => x.mode === "read"));
  assert.equal(move(jobs, 0, -1), jobs);
  assert.equal(move(jobs, 4, 0), jobs);
});
test("only the head runs and only when idle, connected and authorized", () => {
  const ready = {
    busy: false,
    paused: false,
    manual: false,
    authorized: true,
    live: true,
  };
  assert.equal(nextJob(jobs, ready), jobs[0]);
  assert.equal(nextJob([], ready), undefined);
  for (const k of Object.keys(ready)) {
    assert.equal(nextJob(jobs, { ...ready, [k]: !ready[k] }), undefined);
  }
});

import {
  authorizedAt,
  accessLabel,
  canAuthorizeUntilDisconnect,
} from "../src/queueLogic.ts";
test("legacy peers offer connection consent only for full access", () => {
  const full = { ai: true, write: true, unattended_write: true };
  const legacy = (grant, mode = "auto", plan = false) =>
    canAuthorizeUntilDisconnect(grant, false, mode, plan);
  assert.equal(legacy(full), true);
  assert.equal(legacy(full, "read"), false);
  assert.equal(legacy(full, "confirm"), false);
  assert.equal(legacy(full, "auto", true), false);
  for (const key of Object.keys(full)) {
    assert.equal(legacy({ ...full, [key]: false }), false);
  }
  assert.equal(legacy({ ...full, temporary: true }), false);
  assert.equal(
    canAuthorizeUntilDisconnect({ ai: true }, true, "read", true),
    true,
  );
});
test("connection authorization survives long queues without changing scope", () => {
  const now = Date.now();
  assert.equal(authorizedAt("connection", now + 86400000), true);
  assert.equal(authorizedAt(now + 900000, now + 900000), false);
  assert.equal(authorizedAt(0, now), false);
  assert.equal(accessLabel("auto", false), "完全访问");
  assert.equal(accessLabel("auto", true), "仅查看");
  assert.equal(accessLabel("read", false), "仅查看");
  assert.equal(accessLabel("confirm", false), "逐次确认");
});
