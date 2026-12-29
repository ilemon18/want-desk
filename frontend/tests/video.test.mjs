import { test } from "node:test";
import assert from "node:assert/strict";
import { videoRequest, frameInterval } from "../src/video.ts";
test("pause follows the last frame even after failure, before reopening", async () => {
  const log = [];
  let release;
  const wait = new Promise((resolve) => {
    release = resolve;
  });
  const frame = videoRequest("a", async () => {
    await wait;
    log.push("frame");
    throw Error("failed");
  });
  const pause = videoRequest("a", async () => log.push("pause"));
  const reopen = videoRequest("a", async () => log.push("reopen"));
  await videoRequest("b", async () => log.push("other"));
  assert.deepEqual(log, ["other"]);
  release();
  await assert.rejects(frame);
  await Promise.all([pause, reopen]);
  assert.deepEqual(log, ["other", "frame", "pause", "reopen"]);
});
test("auto adapts to RTT, manual rate survives a slow link, static frames back off", () => {
  assert.equal(frameInterval(0, 8, 0), 1000 / 60);
  assert.equal(frameInterval(0, 25, 0), 1000 / 30);
  assert.equal(frameInterval(0, 80, 0), 1000 / 15);
  assert.equal(frameInterval(60, 80, 0), 1000 / 60);
  assert.equal(frameInterval(60, 8, 10), 150);
});

import { pixel, wheelSteps, inputQueue, adaptivePolicy } from "../src/video.ts";
test("remote pixels stay in bounds and trackpad deltas accumulate", () => {
  assert.deepEqual(
    [-1, 0, 0.5, 1, 2].map((p) => pixel(p, 100)),
    [0, 0, 50, 99, 99],
  );
  const first = wheelSteps(0, 20, 0);
  assert.equal(first.steps, 0);
  assert.equal(wheelSteps(first.rest, 20, 0).steps, 1);
  assert.equal(wheelSteps(0, -2, 1).steps, -2);
});
test("pending movement is coalesced and release clears stale inputs", async () => {
  const log = [];
  const send = inputQueue(assert.fail);
  let done;
  const block = () =>
    new Promise((resolve) => {
      done = resolve;
    });
  const first = send("down", block);
  void send("mouse_move", async () => log.push(1));
  void send("mouse_move", async () => log.push(2));
  void send("up", async () => log.push(3));
  done();
  await first;
  assert.deepEqual(log, [2, 3]);
  const second = send("down", block);
  void send("mouse_move", async () => log.push(4));
  void send("release", async () => log.push(5));
  done();
  await second;
  assert.deepEqual(log, [2, 3, 5]);
});
test("slow rendering reduces quality and static frames preserve bandwidth estimate", () => {
  const tune = adaptivePolicy();
  const first = tune(1, 0, 10, 0, 60, 1000000, 1000);
  assert.equal(first.level, 0);
  assert.equal(first.throughput, 8);
  assert.deepEqual(tune(1, 0, 10, 15, 1, 0, 1000), first);
});

import { outside, dragAction } from "../src/video.ts";
test("only resolved file drags leave the canvas as native copies", () => {
  const r = { left: -80, top: 2, right: 30, bottom: 101 };
  assert.equal(outside(r, -80, 2), false);
  for (const [x, y] of [
    [-81, 20],
    [30, 60],
    [5, 1],
    [0, 101],
  ])
    assert.equal(outside(r, x, y), true);
  assert.equal(dragAction("left", true, false, true), "export");
  assert.equal(dragAction("left", true, true, false), "wait");
  assert.equal(dragAction("left", true, false, false), "input");
  assert.equal(dragAction("left", false, false, true), "input");
  assert.equal(dragAction("right", true, false, true), "input");
  assert.equal(dragAction(undefined, true, false, true), "input");
});
