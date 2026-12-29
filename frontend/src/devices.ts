import type { Status } from "./api";
export function deviceLists(saved: Status["devices"], found: Status["found"]) {
  const nearby = Object.keys(found);
  const devices = Object.keys({ ...found, ...saved }).sort(
    (a, b) =>
      Number(!!saved[b]?.favorite) - Number(!!saved[a]?.favorite) ||
      (saved[b]?.recent ?? 0) - (saved[a]?.recent ?? 0),
  );
  return { nearby, devices };
}

export function discoveryLists(
  devices: string[],
  nearby: string[],
  saved: Status["devices"],
  found: Status["found"],
  query: string,
) {
  const paired = devices.filter((ip) => saved[ip]);
  const groups = [nearby, paired, paired.filter((ip) => saved[ip].favorite)];
  const term = query.trim().toLowerCase();
  return groups.map((group) =>
    group.filter((ip) =>
      [ip, saved[ip]?.name, found[ip]].some((value) =>
        value?.toLowerCase().includes(term),
      ),
    ),
  );
}

export const tailLabels = {
  Checking: "正在检测",
  Missing: "未检测到 Tailscale",
  Login: "等待登录或设备批准",
  Stopped: "已断开",
  Error: "无法读取 Tailscale 状态",
  Running: "已连接",
};

export function privateDevices(
  peers: Status["tail"]["peers"],
  saved: Status["devices"],
  query: string,
) {
  const term = query.trim().toLowerCase();
  return Object.keys(peers)
    .filter((ip) =>
      [ip, peers[ip].name, peers[ip].dns, saved[ip]?.name].some((s) =>
        s?.toLowerCase().includes(term),
      ),
    )
    .sort(
      (a, b) =>
        Number(peers[b].online === true) - Number(peers[a].online === true) ||
        peers[a].name.localeCompare(peers[b].name),
    );
}
