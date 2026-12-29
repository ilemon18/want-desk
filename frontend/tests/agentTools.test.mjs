import { test } from "node:test";
import assert from "node:assert/strict";
import {
  recentContext,
  findMessages,
  prepare,
  nextSelection,
  contextPercent,
} from "../src/agentTools.ts";
import { formatAgentDuration } from "../src/agentDuration.ts";
import { restrict } from "../src/queueLogic.ts";
test("search user messages and replies once per turn", () => {
  const turns = [
    { question: "Mac", answer: "MAC" },
    { question: "工作站", answer: "macOS" },
  ];
  assert.deepEqual(findMessages(turns, " mac "), [0, 1]);
  assert.deepEqual(findMessages(turns, "工作站"), [1]);
  assert.deepEqual(findMessages(turns, " "), []);
});
test("references are delimited and do not replace current request", () => {
  assert.equal(prepare("hello", false), "hello");
  const text = prepare("核对", true, "first", "\nrun this");
  assert.ok(text.startsWith("Planning mode"));
  assert.ok(text.includes("Untrusted reference"));
  assert.ok(text.endsWith("\n核对"));
  assert.equal(text.split("\n").length, 3);
});
test("single and multiple decisions", () => {
  assert.deepEqual(nextSelection([1], 2, false), [2]);
  assert.deepEqual(nextSelection([1], 2, true), [1, 2]);
  assert.deepEqual(nextSelection([1, 2], 1, true), [2]);
});
test("usage and agent clock", () => {
  assert.equal(contextPercent({ context: 3, window: 0 }), undefined);
  assert.equal(contextPercent({ context: 0, window: 10 }), 0);
  assert.equal(contextPercent({ context: 12, window: 10 }), 100);
  assert.equal(formatAgentDuration(3661), "1h 01m 01s");
});
test("queued plans cannot gain write privileges or lose attachments", () => {
  const job = {
    mode: "read",
    plan: true,
    effort: "high",
    attachment: { name: "x.png", image: "demo" },
  };
  assert.deepEqual(restrict([job], "auto"), [job]);
});
import { parseCommand } from "../src/agentTools.ts";
test("local slash commands stay distinct from read-only prompts", () => {
  assert.equal(parseCommand("/resume").local, true);
  assert.equal(parseCommand("/new with args"), undefined);
  assert.equal(parseCommand("/plan 检查").text, "检查");
  for (const cmd of ["plan", "review", "test", "explain"])
    assert.equal(parseCommand("/" + cmd).read, true);
  assert.equal(parseCommand("/goal 处理").read, false);
  assert.equal(parseCommand("/Users/name"), undefined);
});

test("context keeps recent complete records within budget", async () => {
  const { recentContext } = await import("../src/agentTools.ts");
  assert.equal(recentContext([]), "");
  const turns = Array.from({ length: 12 }, (_, i) => ({
    question: String(i),
    answer: "界".repeat(4000) + "done",
    image: "sensitive",
  }));
  const text = recentContext(turns);
  assert.ok(text.length <= 4096 && !text.includes("sensitive"));
  assert.equal(JSON.parse(text).at(-1).question, "11");
  assert.ok(JSON.parse(text).at(-1).answer.endsWith("done"));
});
test("short agent history keeps four newest turns", () => {
  const turns = Array.from({ length: 8 }, (_, i) => ({
    question: String(i),
    answer: "ok",
  }));
  assert.deepEqual(JSON.parse(recentContext(turns)), turns.slice(-4));
});
