import {
  Pause,
  Play,
  ListChecks,
  CircleStop,
  Square,
  PanelsTopLeft,
  ListPlus,
  History,
  Bell,
  Monitor,
  X,
} from "lucide-react";
import { authorizedAt, type AccessEnd } from "./queueLogic";
import { useState } from "react";
export const tasks = new Map<
  string,
  {
    pending: string[];
    history: { text: string; result: string }[];
    ip: string;
    busy: boolean;
    available: boolean;
    paused: boolean;
    queue: number;
    question?: string;
    tool?: string;
    error?: string;
    answer?: string;
    until: AccessEnd;
    started: number;
    pause: (v: boolean) => void;
    stop: () => void;
    add: (text: string, at: number) => void;
  }
>();
export function notify(text: string) {
  try {
    if ("Notification" in window && Notification.permission === "granted")
      new Notification("WantDesk", { body: text });
  } catch {}
}
export function TaskCenter({
  close,
  open,
  name,
}: {
  close: () => void;
  open: (id: string) => void;
  name: (ip: string) => string;
}) {
  const [chosen, choose] = useState<string[]>([]),
    [text, edit] = useState(""),
    [delay, setDelay] = useState(0),
    [note, msg] = useState("");

  const devices = [...tasks];
  const selected = chosen.filter((id) => tasks.get(id)?.available);
  function enqueue() {
    const at = Date.now() + delay * 60000;
    const targets = chosen.map((id) => tasks.get(id));
    if (targets.some((t) => !t?.available || !authorizedAt(t.until, at))) {
      choose([]);
      msg("设备不可用或授权即将到期，请重选设备或重新授权。");
      return;
    }
    targets.forEach((t) => t!.add(text.trim(), at));
    msg("已加入 " + targets.length + " 台设备队列");
    choose([]);
    edit("");
  }
  return (
    <div className="shade">
      <div role="dialog" aria-labelledby="task-title" className="board">
        <header>
          <h2 id="task-title" className="fill">
            <ListChecks />
            任务中心
          </h2>
          {"Notification" in window && (
            <button
              title="允许任务通知"
              aria-label="允许任务通知"
              onClick={() =>
                Notification.requestPermission()
                  .then((p) =>
                    msg(p === "granted" ? "已允许通知" : "未允许通知"),
                  )
                  .catch(() => msg("系统通知不可用"))
              }
            >
              <Bell />
            </button>
          )}
          {devices.length > 0 && (
            <button onClick={() => tasks.forEach((t) => t.stop())}>
              <CircleStop />
              停止全部 Agent
            </button>
          )}
          <button title="关闭" aria-label="关闭任务中心" onClick={close}>
            <X />
          </button>
        </header>
        {!devices.length ? (
          <div className="task-empty">
            <Monitor size={30} />
            <strong>暂无可用设备</strong>
            <p>连接设备并启用 Agent，即可分配只读任务。</p>
          </div>
        ) : (
          <>
            <div className="row task-heading">
              <h3 className="fill">选择设备</h3>
              <small>
                已选 {selected.length} / {devices.length} 台
              </small>
            </div>
            <div className="task-devices">
              {devices.map(([id, t]) => {
                const status = t.busy
                  ? "执行中 · " +
                    Math.floor((Date.now() - t.started) / 1000) +
                    " 秒"
                  : t.error
                    ? "未完成"
                    : t.answer
                      ? "已回复"
                      : t.available
                        ? "可用"
                        : "未授权或已接管";
                const result = t.busy
                  ? t.tool
                  : t.error ||
                    [t.tool, t.answer?.slice(0, 140)]
                      .filter(Boolean)
                      .join(" · ");
                return (
                  <article key={id}>
                    <div className="row">
                      <label className="fill">
                        <input
                          type="checkbox"
                          disabled={!t.available}
                          checked={selected.includes(id)}
                          onChange={(e) => {
                            msg("");
                            choose(
                              e.target.checked
                                ? [...selected, id]
                                : selected.filter((k) => k !== id),
                            );
                          }}
                        />
                        <span title={name(t.ip)}>{name(t.ip)}</span>
                      </label>
                      <small
                        className={t.busy ? "online" : t.error ? "error" : ""}
                      >
                        {status}
                      </small>
                      {!!t.queue && (
                        <button
                          disabled={t.paused && !t.available}
                          onClick={() => t.pause(!t.paused)}
                        >
                          {t.paused ? <Play /> : <Pause />}
                          {t.paused ? "继续" : "暂停"}
                        </button>
                      )}
                      {t.busy && (
                        <button onClick={t.stop}>
                          <Square />
                          停止
                        </button>
                      )}
                      <button onClick={() => open(id)}>
                        <PanelsTopLeft />
                        工作台
                      </button>
                    </div>
                    <div className="task-info">
                      {t.question && <p title={t.question}>{t.question}</p>}
                      {result && <small title={result}>{result}</small>}
                      {t.pending.length > 0 && (
                        <details>
                          <summary>
                            {t.paused ? "已暂停" : "排队中"} ·{" "}
                            {t.pending.length}
                          </summary>
                          <ol>
                            {t.pending.map((q, i) => (
                              <li key={i}>{q}</li>
                            ))}
                          </ol>
                        </details>
                      )}
                      {t.history.length > 0 && (
                        <details>
                          <summary>
                            <History />
                            历史任务 · {t.history.length}
                          </summary>
                          {t.history.map((m, i) => (
                            <details key={i}>
                              <summary>{m.text}</summary>
                              <p>{m.result}</p>
                            </details>
                          ))}
                        </details>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>
            <div className="task-input">
              <label htmlFor="task-text">只读任务</label>
              <textarea
                id="task-text"
                rows={3}
                placeholder="描述要查看或检查的内容"
                value={text}
                onChange={(e) => {
                  edit(e.target.value);
                  msg("");
                }}
              />
              <div className="row">
                <small className="fill" role="status">
                  {note || "任务按顺序执行，断开后清空队列。"}
                </small>
                <select
                  aria-label="排队时间"
                  value={delay}
                  onChange={(e) => setDelay(+e.target.value)}
                >
                  {[0, 1, 5, 10].map((n) => (
                    <option value={n} key={n}>
                      {n ? n + " 分钟后" : "立即排队"}
                    </option>
                  ))}
                </select>
                <button
                  className="primary"
                  disabled={!text.trim() || !selected.length}
                  onClick={enqueue}
                >
                  <ListPlus />
                  加入队列
                </button>
              </div>
            </div>
          </>
        )}
        {!devices.length && note && (
          <small className="task-note" role="status">
            {note}
          </small>
        )}
      </div>
    </div>
  );
}
