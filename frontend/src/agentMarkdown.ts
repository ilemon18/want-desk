import { createElement } from "react";
import type { Options } from "react-markdown";
import remarkGfm from "remark-gfm";

export const agentMarkdown: Options = {
  remarkPlugins: [remarkGfm],
  skipHtml: true,
  components: {
    // Replies must not load remote resources or navigate the desktop WebView.
    img: ({ alt }) => alt ?? null,
    a: ({ children }) => createElement("span", null, children),
    table: ({ children }) =>
      createElement(
        "div",
        { className: "table-scroll" },
        createElement("table", null, children),
      ),
  },
};
