import { test } from "node:test";
import assert from "node:assert/strict";
import { receiverTitle } from "../src/receiverState.ts";
test("receiver distinguishes permission, deliberate stop, and actual guest access", () => {
  const state = {
    requested: true,
    sharing: true,
    permissions: null,
    incoming: null,
  };
  assert.equal(receiverTitle(state), "等待远程连接");
  assert.equal(
    receiverTitle({ ...state, sharing: false, permissions: 2 }),
    "请先开启屏幕录制权限",
  );
  assert.equal(
    receiverTitle({ ...state, requested: false, sharing: false }),
    "已停止共享",
  );
  assert.equal(receiverTitle({ ...state, permissions: 1 }), "可以远程查看");
  for (const control of [true, false])
    assert.equal(
      receiverTitle({ ...state, incoming: { control } }),
      control ? "正在被远程控制" : "正在共享屏幕",
    );
});
