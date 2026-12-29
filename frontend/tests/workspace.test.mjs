import { test } from "node:test";
import assert from "node:assert/strict";
import { retryAfter } from "../src/recovery.ts";
import { adapt } from "../src/video.ts";
import { nextJob } from "../src/queueLogic.ts";
test("retry only timeouts and stop after four attempts", () => {
  for (const reason of [
    "已拒绝",
    "设备身份已变化",
    "已停止",
    "已撤销",
    "连接被关闭",
  ])
    assert.equal(retryAfter(0, 1, reason), undefined);
  for (let i = 0; i < 4; i++) {
    const start = Date.now();
    const r = retryAfter(4, i, "deadline has elapsed");
    assert.equal(r.epoch, 4);
    assert.ok(
      r.at >= start + 1000 * 2 ** i && r.at <= Date.now() + 1000 * 2 ** i,
    );
  }
  assert.equal(retryAfter(4, 4, "timed out"), undefined);
});
test("adaptive video downshifts under pressure and waits for sustained headroom", () => {
  for (const args of [
    [90, 0, 10],
    [10, 5, 10],
    [10, 0, 115],
  ])
    assert.equal(adapt(2, 0, ...args, 0).level, 1);
  assert.equal(adapt(0, 0, 100, 0, 100, 0).level, 0);
  assert.deepEqual(adapt(1, 4, 80, 1, 10, 12), { level: 1, good: 0 });
  assert.equal(adapt(1, 3, 10, 0, 20, 0).level, 1);
  assert.equal(adapt(1, 4, 10, 0, 20, 0).level, 2);
});
test("scheduled work respects order, pause and authorization", () => {
  const state = {
    live: true,
    authorized: true,
    manual: false,
    busy: false,
    paused: false,
  };
  const first = { mode: "read", at: Date.now() + 60000 };
  assert.equal(nextJob([first, {}], state), undefined);
  first.at = Date.now() - 1;
  assert.equal(nextJob([first], { ...state, paused: true }), undefined);
  assert.equal(nextJob([first], { ...state, authorized: false }), undefined);
  assert.equal(nextJob([first], state), first);
});
