import { createInterface } from "node:readline";
import { start } from "./session.mjs";
import { run } from "./actions.mjs";
import { resolve } from "./snapshot.mjs";
let session, approval, launch;
async function target(q) {
  const page = session.page;
  const item = q.snapshot ? await resolve(session, q) : null;
  return {
    page,
    url: page?.url(),
    description: {
      site: page?.url().split(/[?#]/)[0],
      frame: item?.frame.url().split(/[?#]/)[0],
      control: item?.info,
    },
  };
}
const lines = createInterface({ input: process.stdin });
async function stop() {
  if (launch) await launch.catch(() => {});
  await session?.ctx.close().catch(() => {});
  process.exit(0);
}
lines.on("close", stop);
process.on("SIGTERM", stop);
for await (const line of lines) {
  const { method, params, id } = JSON.parse(line);
  const reply = { jsonrpc: "2.0", id };
  try {
    if (method === "start") {
      launch = start(params);
      session = await launch;
      reply.result = { ready: true };
    } else if (method === "preview") {
      approval = await target(params);
      reply.result = approval.description;
    } else {
      if (approval) {
        const a = approval;
        approval = null;
        if (a.page !== session.page || a.url !== session.page?.url())
          throw Object.assign(new Error(), { code: "stale" });
      }
      reply.result = await run(session, params);
    }
  } catch (e) {
    reply.error = {
      code: -32000,
      message: ["stale", "denied"].includes(e.code)
        ? e.code
        : e.name === "TimeoutError"
          ? "unknown"
          : "failed",
    };
  }
  console.log(JSON.stringify(reply));
}
