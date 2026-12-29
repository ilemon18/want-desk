import { test } from "node:test";
import assert from "node:assert/strict";
import { startStatusSync } from "../src/statusSync.ts";

test("startup reads status even if the subscription never replies", () => {
  let notify;
  let reads = 0;
  startStatusSync(
    () => reads++,
    (listener) => {
      notify = listener;
      return new Promise(() => {});
    },
  );
  assert.equal(reads, 1);
  notify();
  assert.equal(reads, 2);
});

test("a missing desktop channel does not block the initial status read", () => {
  let reads = 0;
  startStatusSync(() => reads++);
  assert.equal(reads, 1);
});
