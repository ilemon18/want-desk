import type { Status } from "./api";
export function receiverTitle(
  st: Pick<Status, "incoming" | "requested" | "sharing" | "permissions">,
) {
  if (!st.requested) return "已停止共享";
  if (!st.sharing) return "请先开启屏幕录制权限";
  if (st.incoming)
    return st.incoming.control ? "正在被远程控制" : "正在共享屏幕";
  return st.permissions === 1 ? "可以远程查看" : "等待远程连接";
}
