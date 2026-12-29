import { test } from "node:test";
import assert from "node:assert/strict";
import { clipboardSync, pasteShortcut } from "../src/clipboard.ts";

test("paste waits for a fresh exchange behind an active poll", async () => {
  const calls = [];
  let release;
  const wait = new Promise((resolve) => {
    release = resolve;
  });
  const sync = clipboardSync(
    async (start) => {
      calls.push(start);
      if (start) await wait;
      return true;
    },
    () => {},
    assert.fail,
  );
  const paste = sync.flush();
  await Promise.resolve();
  assert.deepEqual(calls, [true]);
  release();
  assert.equal(await paste, true);
  sync.stop();
  assert.deepEqual(calls, [true, false]);
});

test("failed sync blocks this paste and future shortcuts until reset", async () => {
  const errors = [];
  let stops = 0;
  const sync = clipboardSync(
    async (start) => {
      if (!start) throw "conflict";
    },
    () => stops++,
    (message) => errors.push(message),
  );
  assert.equal(await sync.flush(), false);
  assert.equal(await sync.flush(), false);
  assert.deepEqual(errors, ["conflict"]);
  assert.equal(stops, 1);
});

test("handback cancels pending paste and suppresses late failures", async () => {
  let reject;
  const sync = clipboardSync(
    () =>
      new Promise((_, fail) => {
        reject = fail;
      }),
    () => {},
    assert.fail,
  );
  await Promise.resolve();
  const paste = sync.flush();
  sync.stop();
  reject("closed");
  assert.equal(await paste, false);
});

test("paste detection preserves plain typing and other shortcuts", () => {
  for (const key of ["primary", "ctrl", "meta"])
    assert.ok(pasteShortcut("V", [key, "shift"]));
  assert.ok(pasteShortcut("Insert", ["shift"]));
  assert.equal(pasteShortcut("v", []), false);
  assert.equal(pasteShortcut("c", ["primary"]), false);
});

test("a newer copy during paste cannot send the old shortcut", async () => {
  const errors = [];
  const sync = clipboardSync(async () => false, () => {}, (e) => errors.push(e));
  assert.equal(await sync.flush(), false);
  assert.equal(errors.length, 1);
});
