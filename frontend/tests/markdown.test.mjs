import { test } from "node:test";
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import Markdown from "react-markdown";
import { agentMarkdown } from "../src/agentMarkdown.ts";

const render = (text) =>
  renderToStaticMarkup(createElement(Markdown, agentMarkdown, text));

test("streamed device configuration becomes a scrollable GFM table", () => {
  const start = "这是一台 **ThinkBook**。\n\n| 项目 | 配置 |\n";
  assert.match(render(start), /<strong>ThinkBook<\/strong>/);
  const html = render(
    start + "|---|---|\n| 处理器 | AMD Ryzen 5 |\n| 内存 | 16 GB |",
  );
  assert.match(html, /class="table-scroll"><table>/);
  assert.match(html, /<th>配置<\/th>/);
  assert.match(html, /<td>16 GB<\/td>/);
  assert.equal(html.match(/<tr>/g).length, 3);
});

test("GFM replies preserve code and tasks without loading images or navigating", () => {
  const html = render(
    "- [x] ~~完成~~\n\n~~~sh\necho a | cat\n~~~\n\n![示意图](https://example.org/a.png) https://example.org\n\n<script>alert(1)</script>",
  );
  assert.match(html, /type="checkbox"/);
  assert.match(html, /<del>完成<\/del>/);
  assert.match(html, /<pre><code class="language-sh">echo a \| cat/);
  assert.doesNotMatch(html, /<(script|img|a)\b/);
});
