import { useState } from "react";
import { Copy, ScreenShare, Settings2 } from "lucide-react";
import type { Status } from "./api";
import { receiverTitle } from "./receiverState";
import { PermissionGuide } from "./PermissionGuide";
import logo from "../../icons/logo.svg";
export function Receiver({
  st,
  settings,
  switchMode,
  change,
}: {
  st: Status;
  settings: () => void;
  switchMode: () => void;
  change: (op: string, args?: object) => void;
}) {
  const [message, setMessage] = useState("");
  const peer = st.incoming;
  return (
    <section className="receiver fill">
      <header>
        <span className="brand fill">
          <img src={logo} width="26" alt="" />
          WantDesk
        </span>
        <button onClick={settings}>
          <Settings2 />
          设置{st.update.action === "install" && " · 有更新"}
        </button>
        <button onClick={switchMode}>切换模式</button>
      </header>
      <div className="mode-page">
        <ScreenShare size={42} className={st.sharing ? "ready" : ""} />
        <h1 role="status">{receiverTitle(st)}</h1>
        {peer ? (
          <p>
            {peer.name} {peer.ip} · {peer.ai && "AI "}
            {peer.control ? "允许控制" : "仅查看"}
          </p>
        ) : (
          st.sharing && <p>请在另一台电脑上选择此设备或输入下方地址</p>
        )}
        <div className="mode-panel">
          <strong>{st.localName}</strong>
          {!st.local.length && <small>暂无局域网地址</small>}
          {st.local.map((ip) => (
            <div key={ip} className="row">
              <span className="fill">{ip}</span>
              <button
                title={"复制 " + ip}
                onClick={async () => {
                  try {
                    await navigator.clipboard.writeText(ip);
                    setMessage("已复制 " + ip);
                  } catch {
                    setMessage("复制失败，请手动选择地址");
                  }
                }}
              >
                <Copy />
                复制
              </button>
            </div>
          ))}
          {message && <small role="status">{message}</small>}
        </div>
        <PermissionGuide permissions={st.permissions} change={change} />
        <div className="row">
          {peer && (
            <button
              className="outline"
              onClick={() => change("disconnect_guest")}
            >
              断开连接
            </button>
          )}
          <button
            className={st.requested ? "error" : "primary"}
            onClick={() => change("share", { value: !st.requested })}
          >
            {st.requested ? "停止共享" : "重新开启"}
          </button>
        </div>
      </div>
    </section>
  );
}
