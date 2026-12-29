import { Plus, Globe, Trash2, Activity, Puzzle, Save, RotateCcw } from "lucide-react";
import { useState } from "react";
export type BrowserSettings = {
  enabled: boolean;
  channel: string;
  persistent: boolean;
  hidden: boolean;
};
export function AutomationSettings({
  value,
  channels,
  change,
}: {
  value: BrowserSettings;
  channels: string[];
  change: (op: string, args?: object) => void;
}) {
  const [confirm, setConfirm] = useState(false);
  const update = (patch: Partial<BrowserSettings>) =>
    change("browser", { value: { ...value, ...patch } });
  return (
    <>
      <h3><Globe />浏览器自动化 · Playwright</h3>
      <label>
        <input
          type="checkbox"
          checked={value.enabled}
          disabled={!channels.length && !value.enabled}
          onChange={(e) => update({ enabled: e.target.checked })}
        />
        允许已授权的内置 Agent 使用独立浏览器
      </label>
      <small>
        {channels.length
          ? "断开连接后设置，并为设备开启「AI 浏览器」。网页内容可能发送给模型。"
          : "未检测到可用驱动或浏览器，请安装 Chrome 或 Edge 并检查应用版本。"}
      </small>
      <label>
        默认浏览器{" "}
        <select
          value={value.channel}
          onChange={(e) => update({ channel: e.target.value })}
        >
          <option value="">自动选择</option>
          {channels.map((c) => (
            <option key={c} value={c}>
              {c === "chrome" ? "Chrome" : "Edge"}
            </option>
          ))}
        </select>
      </label>
      <label>
        <input
          type="checkbox"
          checked={!value.hidden}
          onChange={(e) => update({ hidden: !e.target.checked })}
        />
        显示浏览器窗口
      </label>
      <label>
        <input
          type="checkbox"
          checked={value.persistent}
          onChange={(e) => update({ persistent: e.target.checked })}
        />
        保留专用浏览器登录状态
      </label>
      <small>
        {value.persistent
          ? "显示窗口后可手动登录。获准设备共享登录状态，请仅授权可信设备。"
          : "每轮结束后清理临时会话。"}
      </small>
      {confirm ? (
        <div className="row">
          清除所有登录状态和网站数据？
          <button
            onClick={() => {
              setConfirm(false);
              change("clear_browser");
            }}
          >
            <Trash2 />确认清除
          </button>
          <button onClick={() => setConfirm(false)}>取消</button>
        </div>
      ) : (
        <button className="error" onClick={() => setConfirm(true)}><Trash2 />清除专用浏览器数据</button>
      )}
      <details>
        <summary><Activity />自动化诊断</summary>可用浏览器 · {channels.join(" / ") || "无"}
        <br />
        会话 · {value.persistent ? "专用持久" : "临时"} ·{" "}
        {value.hidden ? "无头" : "可见"}
      </details>
    </>
  );
}

export function LocalPlugins({ value, change }: {
  value: Record<string, unknown[]>;
  change: (op: string, args: object) => void;
}) {
  const saved = JSON.stringify(value, null, 2);
  const [draft, edit] = useState(saved);
  const [error, warn] = useState("");
  return (
    <details>
      <summary><Puzzle />本机插件 · 已保存 {Object.keys(value).length} 个</summary>
      <small>
        获准设备会收到插件名。步骤以明文保存在本机，请勿填写密码。
      </small>
      <small>
        运行前会显示全部步骤供确认。断开连接后可保存，输入 <code>{"{}"}</code> 可清空插件。
      </small>
      <textarea aria-label="插件 JSON" rows={8} style={{ width: "100%" }}
        value={draft} onChange={(e) => { edit(e.target.value); warn(""); }} />
      {error && <small role="alert">{error}</small>}
      <button onClick={() => {
        try {
          const plugins = JSON.parse(draft);
          change("plugins", { value: plugins });
          edit(JSON.stringify(plugins, null, 2));
        } catch { warn("请检查 JSON 格式"); }
      }} disabled={draft === saved}><Save />保存插件</button>
      <button onClick={() => { edit(saved); warn(""); }}><RotateCcw />还原</button>
      <button disabled={draft !== saved || !!value.系统概览}
        onClick={() => edit(JSON.stringify({ ...value, 系统概览: [{action:"system"}, {action:"processes"}] }, null, 2))}>
        <Plus />添加示例
      </button>
    </details>
  );
}
