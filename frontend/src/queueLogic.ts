import type { Grant } from "./api";

export const permissions = {
  read: "仅查看",
  confirm: "逐次确认",
  auto: "自动操作",
};
export type Mode = keyof typeof permissions;
export type Job = {
  at?: number;
  plan?: boolean;
  quote?: string;
  effort?: string;
  attachment?: { name: string; image?: string; text?: string };
  key: number;
  question: string;
  mode: Mode;
  model: string;
};

export function availableModes(g: Grant, perTurn: boolean): Mode[] {
  if (!g.ai) return [];
  const modes: Mode[] = ["read"];
  if (g.write) {
    if (!g.unattended_write || perTurn) modes.push("confirm");
    if (g.unattended_write) modes.push("auto");
  }
  return modes;
}

// Lowering permission also restricts pending work. Raising it never upgrades old requests.
export function restrict(items: Job[], mode: Mode) {
  const rank = { read: 0, confirm: 1, auto: 2 };
  return items.map((job) =>
    rank[job.mode] > rank[mode] ? { ...job, mode } : job,
  );
}

export function move(items: Job[], key: number, to: number) {
  const from = items.findIndex((x) => x.key === key);
  if (from < 0 || to < 0 || to >= items.length) return items;
  const next = items.slice();
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

export function nextJob(
  items: Job[],
  state: {
    busy: boolean;
    paused: boolean;
    manual: boolean;
    authorized: boolean;
    live: boolean;
  },
) {
  if (
    state.busy ||
    state.paused ||
    state.manual ||
    !state.authorized ||
    !state.live
  )
    return;
  if ((items[0]?.at ?? 0) > Date.now()) return;
  return items[0];
}

export type AccessEnd = number | "connection";
export function authorizedAt(end: AccessEnd, at: number) {
  return end === "connection" || at < end;
}
export function canAuthorizeUntilDisconnect(
  grant: Grant,
  supported: boolean,
  mode: Mode,
  plan: boolean,
) {
  if (!grant.ai || grant.temporary) return false;
  return (
    supported ||
    (mode === "auto" && !plan && !!grant.write && !!grant.unattended_write)
  );
}

export function accessLabel(mode: Mode, plan: boolean) {
  return mode === "auto" && !plan
    ? "完全访问"
    : plan
      ? permissions.read
      : permissions[mode];
}
