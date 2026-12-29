import {
  FolderUp,
  Save,
  Power,
  Activity,
  ScanLine,
  CircleStop,
} from "lucide-react";
import { useTransfer, type Transfer } from "./fileTransfer";
import { tailLabels } from "./devices";
import { useState } from "react";
import { call, type Grant, type Status } from "./api";
export const labels = {
  control: "人工键鼠",
  clip: "文本剪贴板",
  clip_sync: "允许双向自动同步（需人工键鼠和文本剪贴板）",
  files: "双向文件传输（逐个确认）",
  ai: "AI 查看",
  write: "AI 写入",
  unattended_write: "免确认桌面和浏览器写入",
  browser: "AI 浏览器（含专用登录状态）",
  commands: "AI 命令执行（可读写任意用户文件，逐次确认）",
  auto: "下次自动接受连接",
};
export function Editor({
  id,
  grant,
  save,
}: {
  id: string;
  grant: Grant;
  save: (g: Grant) => void;
}) {
  const [value, set] = useState(grant);
  return (
    <>
      {Object.entries(labels).map(([k, v]) => (
        <label key={k}>
          <input
            type="checkbox"
            checked={!!value[k]}
            disabled={
              (k === "clip_sync" && (!value.control || !value.clip)) ||
              ((k === "write" || k === "browser") && !value.ai) ||
              ((k === "unattended_write" || k === "commands") && !value.write)
            }
            onChange={(e) => {
              const g = { ...value, [k]: e.target.checked };
              if (!g.control || !g.clip) g.clip_sync = false;
              if (!g.ai) g.browser = g.write = false;
              if (!g.write) g.commands = g.unattended_write = false;
              set(g);
            }}
          />
          {v}
        </label>
      ))}
      <button
        title={id}
        disabled={JSON.stringify(grant) === JSON.stringify(value)}
        onClick={() => save(value)}
      >
        <Save />
        保存权限并断开该设备
      </button>
    </>
  );
}
export function Wake({ pin }: { pin: string }) {
  const key = "wake/" + pin;
  const [mac, set] = useState(localStorage.getItem(key) || ""),
    [message, show] = useState("");
  return (
    <div>
      <div className="row">
        <input
          placeholder="网卡 MAC 地址"
          value={mac}
          onChange={(e) => set(e.target.value)}
        />
        <button
          onClick={() =>
            call("wake", { mac })
              .then(() => {
                localStorage.setItem(key, mac);
                show("已广播，请稍后刷新");
              })
              .catch((e) => show(String(e)))
          }
        >
          <Power />
          唤醒
        </button>
      </div>
      <small>{message || "对方网卡需支持并启用局域网唤醒"}</small>
    </div>
  );
}
export function Diagnostics({ st }: { st: Status }) {
  const [result, set] = useState("");
  async function test() {
    set("正在检查…");
    const cli = await call<string>("codex").catch(() => "未找到");
    try {
      const { permissions: p, displays } = await call<{
        permissions: number | null;
        displays: number;
      }>("diagnose");
      set(
        [
          "Tailscale · " + tailLabels[st.tail.status],
          "局域网地址 · " + st.local.length,
          ...(st.role === "controller"
            ? ["发现服务 · " + (st.browsing ? "运行中" : "未就绪")]
            : ["共享 · " + (st.sharing ? "已开启" : "未开启")]),
          "显示器 · " + displays,
          ...(p === null || st.role !== "receiver"
            ? []
            : [
                "屏幕录制 · " + (p & 1 ? "已授权" : "请在系统设置中开启"),
                "辅助功能 · " + (p & 2 ? "已授权" : "请在系统设置中开启"),
              ]),
          "Codex · " + cli,
        ].join("\n"),
      );
    } catch {
      set("无法枚举显示器，请检查系统权限");
    }
  }
  return (
    <details>
      <summary>
        <Activity />
        连接诊断
      </summary>
      <pre>{result}</pre>
      <button onClick={test}>
        <ScanLine />
        检查本机环境
      </button>
    </details>
  );
}
export function Files({
  id,
  host = false,
  shared,
}: {
  id: string;
  host?: boolean;
  shared?: Transfer;
}) {
  const local = useTransfer(id, host);
  const { send, message, busy, cancel, show } = shared ?? local;
  return (
    <details className="files">
      <summary>
        <FolderUp />
        {host ? "发送给来访设备" : "文件传输"}
      </summary>
      <div
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          void send(Array.from(e.dataTransfer.files));
        }}
      >
        拖入或选择文件。对方确认后，文件将保存到对方的「下载/WantDesk」文件夹。
        <input
          type="file"
          multiple
          disabled={busy}
          onChange={(e) => {
            void send(Array.from(e.target.files || []));
            e.target.value = "";
          }}
        />
        <small>{message}</small>
        {busy && (
          <button
            onClick={() => {
              cancel.current = true;
              show("正在取消…");
            }}
          >
            <CircleStop />
            取消传输
          </button>
        )}
      </div>
    </details>
  );
}
