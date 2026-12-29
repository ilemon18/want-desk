import { useState, type Dispatch, type SetStateAction } from "react";
import {
  Play,
  Pause,
  Trash2,
  Check,
  ChevronDown,
  ChevronRight,
  ArrowUp,
  ArrowDown,
  Pencil,
  X,
  ChevronsUp,
} from "lucide-react";
import { move, permissions, type Job } from "./queueLogic";

export function AgentQueue({
  items,
  setItems,
  paused,
  pause,
  available,
}: {
  items: Job[];
  setItems: Dispatch<SetStateAction<Job[]>>;
  paused: boolean;
  pause: (v: boolean) => void;
  available: boolean;
}) {
  const [expanded, expand] = useState(true),
    [editing, edit] = useState<Job>();
  return (
    <div className="pending">
      <div className="row">
        <button aria-expanded={expanded} onClick={() => expand(!expanded)}>
          {expanded ? <ChevronDown /> : <ChevronRight />}
          {paused ? "已暂停" : "待发送"} · {items.length}
        </button>
        <span className="fill" />
        <button
          disabled={!!editing || (paused && !available)}
          onClick={() => pause(!paused)}
        >
          {paused ? <Play /> : <Pause />}
          {paused ? "继续" : "暂停"}
        </button>
        <button onClick={() => setItems([])}>
          <Trash2 />
          清空
        </button>
      </div>
      {expanded && (
        <ol>
          {items.map((job, i) => (
            <li key={job.key}>
              {editing?.key === job.key ? (
                <>
                  <textarea
                    autoFocus
                    aria-label="编辑排队消息"
                    rows={3}
                    value={editing.question}
                    onChange={(e) =>
                      edit({ ...editing, question: e.target.value })
                    }
                  />
                  <div className="row">
                    <button onClick={() => edit(undefined)}>取消</button>
                    <button
                      disabled={!editing.question.trim()}
                      onClick={() => {
                        setItems((old) =>
                          old.map((x) =>
                            x.key === job.key
                              ? { ...x, question: editing.question.trim() }
                              : x,
                          ),
                        );
                        edit(undefined);
                      }}
                    >
                      <Check />
                      保存
                    </button>
                  </div>
                </>
              ) : (
                <>
                  <div className="row">
                    <span title={job.question} className="job-text">
                      {i + 1}. {job.question}
                    </span>
                    <button
                      title="编辑"
                      disabled={!!editing}
                      onClick={() => {
                        pause(true);
                        edit(job);
                      }}
                    >
                      <Pencil />
                    </button>
                    <button
                      title="移除"
                      onClick={() =>
                        setItems((old) => old.filter((x) => x.key !== job.key))
                      }
                    >
                      <X />
                    </button>
                  </div>
                  <div className="row">
                    <small className="fill">
                      {job.at
                        ? new Date(job.at).toLocaleTimeString() + " 起 · "
                        : ""}
                      {job.plan ? "计划" : permissions[job.mode]}
                      {job.attachment ? " · " + job.attachment.name : ""}
                      {job.quote ? " · 含引用" : ""}
                      {job.effort ? " · " + job.effort : ""} ·{" "}
                      {job.model || "默认模型"}
                    </small>
                    <button
                      title="移到最前"
                      disabled={!i}
                      onClick={() => setItems((old) => move(old, job.key, 0))}
                    >
                      <ChevronsUp />
                    </button>
                    <button
                      title="上移"
                      disabled={!i}
                      onClick={() =>
                        setItems((old) => move(old, job.key, i - 1))
                      }
                    >
                      <ArrowUp />
                    </button>
                    <button
                      title="下移"
                      disabled={i === items.length - 1}
                      onClick={() =>
                        setItems((old) => move(old, job.key, i + 1))
                      }
                    >
                      <ArrowDown />
                    </button>
                  </div>
                </>
              )}
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
