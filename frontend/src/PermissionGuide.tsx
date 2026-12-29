import { CheckCircle2 } from "lucide-react";
export function PermissionGuide({
  permissions,
  change,
}: {
  permissions: number | null;
  change: (op: string, args?: object) => void;
}) {
  if (permissions === null)
    return (
      <small>请保持电脑已登录且未锁屏。防火墙提示时仅允许专用网络访问。</small>
    );
  if (permissions === 3)
    return (
      <small className="ready">
        <CheckCircle2 size={16} />
        权限已就绪
      </small>
    );
  return (
    <div className="mode-panel">
      <div className="row">
        <strong className="fill">系统权限</strong>
        <button onClick={() => change("status")}>重新检测</button>
      </div>
      {(["screen", "access"] as const).map((kind, i) => (
        <div className="row" key={kind}>
          <span className="fill">
            {i ? "辅助功能 · 控制键鼠" : "屏幕录制 · 查看屏幕"}
          </span>
          {permissions & (1 << i) ? (
            <span className="ready">已开启</span>
          ) : (
            <button
              className="primary"
              onClick={() => change("permission", { kind })}
            >
              去开启
            </button>
          )}
        </div>
      ))}
      <small>
        若系统要求重启，请退出应用后重新打开。开启辅助功能后请重新连接以控制键鼠。
      </small>
    </div>
  );
}
