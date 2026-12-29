import { Trash2, ScrollText, RefreshCw, Copy } from "lucide-react";
import { useState } from "react";
import { call } from "./api";

type Row = {
  time: number;
  event: string;
  trace: number;
  pid: number;
  error: string | null;
  ms: number;
  os: string;
  version: string;
};
export function DiagnosticLog() {
  const [data, set] = useState<{ path: string; rows: Row[] }>(),
    [query, filter] = useState(""),
    [errors, only] = useState(false),
    [note, msg] = useState(""),
    [confirm, ask] = useState(false);
  async function load(clear = false) {
    try {
      set(await call("diagnostic_logs", { clear }));
      msg(clear ? "日志已清空" : "");
      ask(false);
    } catch (e) {
      msg(String(e));
    }
  }
  const rows =
    data?.rows.filter(
      (r) =>
        (!errors || r.error) &&
        [r.event, r.error, "#" + r.trace, String(r.pid)]
          .join(" ")
          .toLowerCase()
          .includes(query.trim().toLowerCase()),
    ) || [];
  return (
    <details
      onToggle={(e) => {
        if (e.currentTarget.open) void load();
      }}
    >
      <summary>
        <ScrollText />
        诊断日志
      </summary>
      <small>
        保留最近两份日志，显示最新 1000 条。可按事件、错误类型或任务编号搜索。
      </small>
      <div className="row">
        <input
          className="fill"
          placeholder="例如 #12 或 timeout"
          value={query}
          onChange={(e) => filter(e.target.value)}
        />
        <button onClick={() => load()}>
          <RefreshCw />
          刷新
        </button>
      </div>
      <div className="row">
        <label className="fill">
          <input
            type="checkbox"
            checked={errors}
            onChange={(e) => only(e.target.checked)}
          />
          仅错误
        </label>
        <button
          disabled={!rows.length}
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(
                rows.map((r) => JSON.stringify(r)).join("\n"),
              );
              msg("已复制筛选结果");
            } catch {
              msg("复制失败，请手动选择日志");
            }
          }}
        >
          <Copy />
          复制结果
        </button>
        {confirm && <button onClick={() => ask(false)}>取消</button>}
        <button
          className="error"
          onClick={() => (confirm ? load(true) : ask(true))}
        >
          <Trash2 />
          {confirm ? "确认清空" : "清空全部"}
        </button>
      </div>
      {note && <p>{note}</p>}
      <small style={{ overflowWrap: "anywhere" }}>{data?.path}</small>
      <div className="logrows">
        {rows.map((r, i) => (
          <div key={i} className={r.error ? "error" : ""}>
            {new Date(r.time * 1000).toLocaleString()} · {r.pid}
            {r.trace ? " #" + r.trace : ""} · {r.event} · {r.error || "OK"} ·{" "}
            {r.ms} ms
          </div>
        ))}
        {!rows.length && "无匹配记录"}
      </div>
    </details>
  );
}
