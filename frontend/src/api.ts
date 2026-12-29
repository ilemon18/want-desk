import { invoke } from "@tauri-apps/api/core";
export type Grant = Record<string, boolean>;
export type Session = {
  ip: string;
  id: string;
  pin: string;
  info: {
    os: string;
    grant: Grant;
    clipboard_sync?: boolean;
    file_drag?:boolean;
    turn_permissions?: boolean;
    connection_access?: boolean;
  };
  displays: { name: string; width: number; height: number }[];
};
export type Status = {
  role: "unselected" | "controller" | "receiver";
  permissions: number | null;
  requested: boolean;
  localName: string;
  aiConnected: boolean;
  connected: string[];
  retry: string[];
  epoch: number;
  filePeer?: string;
  grants: Record<string, Grant>;
  devices: Record<
    string,
    {
      pin: string;
      name: string;
      ai: boolean;
      favorite: boolean;
      recent: number;
    }
  >;
  mcp: boolean;
  dark: boolean;
  auto: boolean;
  update: { action: string; message: string; bound: boolean; auto: boolean };
  scanning: boolean;
  browsing: boolean;
  found: Record<string, string>;
  live: string[];
  local: string[];
  incoming: {
    ip: string;
    name: string | null;
    ai: boolean;
    control: boolean;
  } | null;
  sharing: boolean;
  tailSharing: boolean;
  browser: import("./AutomationSettings").BrowserSettings;
  plugins: Record<string, unknown[]>;
  delegation: boolean;
  cua: boolean;
  tail: {
    status: keyof typeof import("./devices").tailLabels;
    ip: string | null;
    name: string;
    peers: Record<
      string,
      { name: string; dns: string; os: string; online: boolean | null }
    >;
  };
  prompt?: { id: string; title: string; options: boolean; grant: Grant };
};
export const call = <T = void>(op: string, args: object = {}) =>
  invoke<T>("command", { q: { op, ...args } });
export const input = (id: string, op: string, args: object = {}) =>
  call("input", { id, cmd: { op, ...args } });
