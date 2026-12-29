import { MonitorSmartphone, ScreenShare } from "lucide-react";
import logo from "../../icons/logo.svg";
import type { Status } from "./api";

export function RolePicker({
  choose,
  busy,
}: {
  choose: (role: Status["role"]) => void;
  busy: boolean;
}) {
  return (
    <div className="mode-page">
      <div className="brand">
        <img src={logo} width="32" alt="" />
        WantDesk
      </div>
      <h1>你想如何使用这台电脑？</h1>
      <div className="mode-options">
        <button disabled={busy} onClick={() => choose("controller")}>
          <MonitorSmartphone />
          <strong>控制其他电脑</strong>
          <span>连接其他设备，查看屏幕并进行远程操作</span>
        </button>
        <button disabled={busy} onClick={() => choose("receiver")}>
          <ScreenShare />
          <strong>允许远程控制</strong>
          <span>让其他设备查看或操作这台电脑</span>
        </button>
      </div>
      <small>之后可以随时切换模式</small>
    </div>
  );
}
