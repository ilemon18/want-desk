import { useEffect, useState } from "react";
import { RefreshCw, Copy, Network, ExternalLink } from "lucide-react";
import { call, type Status } from "./api";
import { tailLabels } from "./devices";

export function useTailRefresh(active: boolean) {
  useEffect(() => {
    if (!active) return;
    const refresh = () => void call("tail_refresh").catch(() => {});
    refresh();
    const timer = setInterval(refresh, 5000);
    return () => clearInterval(timer);
  }, [active]);
}

export function TailscaleSettings({
  st,
  change,
}: {
  st: Status;
  change: (op: string, args?: object) => void;
}) {
  useTailRefresh(true);
  const { ip, name, status } = st.tail;
  const ready = status === "Running";
  const [message, setMessage] = useState("");
  async function copy(value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setMessage("已复制 " + value);
    } catch {
      setMessage("复制失败，请手动选择地址");
    }
  }
  return (
    <section className="tail-panel" aria-label="私有网络">
      <div className="row">
        <Network size={18} />
        <strong>私有网络</strong>
        <small className="fill">
          <i className={ready ? "lit" : ""} />
          {tailLabels[status]}
        </small>
        <button onClick={() => change("tail_refresh")}>
          <RefreshCw />
          重新检测
        </button>
      </div>
      {ready ? (
        <>
          <small>
            {st.role === "controller"
              ? "在私有网络页面选择设备，或输入名称和地址连接。"
              : st.tailSharing
                ? "同一 Tailscale 网络中的设备可用以下名称或地址连接。"
                : st.sharing
                  ? "开启下方选项后，其他电脑可通过 Tailscale 连接。"
                  : "请先在被控端首页开启共享。"}
          </small>
          {name && (
            <div className="row">
              <span className="fill" title={name}>
                {name}
              </span>
              <button onClick={() => copy(name)}>
                <Copy />
                复制名称
              </button>
            </div>
          )}
          {ip && (
            <div className="row">
              <span className="fill">{ip}</span>
              <button onClick={() => copy(ip)}>
                <Copy />
                复制地址
              </button>
            </div>
          )}
          <small role="status">{message}</small>
        </>
      ) : (
        status !== "Checking" && (
          <>
            <p>
              {
                {
                  Missing: "通过 Tailscale 可跨网络连接电脑。",
                  Login: "请打开 Tailscale 完成登录或联系管理员批准设备。",
                  Stopped: "请在 Tailscale 中恢复连接。",
                  Error:
                    "请检查 Tailscale 是否运行，并确认命令行工具可用后重试。",
                }[status]
              }
            </p>
            <ol>
              <li>两台电脑均安装 Tailscale。</li>
              <li>登录同一个私有网络。</li>
              <li>
                在被控电脑选择「允许远程控制」，并在设置中允许 Tailscale 连接。
              </li>
            </ol>
            <button className="outline" onClick={() => change("tail_download")}>
              下载安装 Tailscale <ExternalLink size={14} />
            </button>
          </>
        )
      )}
      {st.role === "receiver" && (
        <label>
          允许通过 Tailscale 连接到本机
          <input
            type="checkbox"
            role="switch"
            checked={st.tailSharing}
            disabled={!st.tailSharing && (!ready || !st.sharing)}
            onChange={(e) => change("tail_share", { value: e.target.checked })}
          />
        </label>
      )}
    </section>
  );
}
