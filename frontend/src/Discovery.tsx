import { useState } from "react";
import {
  ArrowRight,
  Settings2,
  X,
  Monitor,
  RefreshCw,
  Search,
  Wifi,
  Laptop,
  Radio,
  Star,
  Share2,
  Network,
} from "lucide-react";
import { useTailRefresh } from "./TailscaleSettings";
import { call } from "./api";
import { discoveryLists, privateDevices, tailLabels } from "./devices";
import type { Status } from "./api";

export function Discovery({
  st,
  nearby,
  devices,
  connect,
  pending,
  refresh,
  settings,
  switchMode,
  manual,
}: {
  st?: Status;
  nearby: string[];
  devices: string[];
  connect: (ip: string) => void;
  pending: string;
  refresh: () => void;
  settings: () => void;
  switchMode: () => void;
  manual: boolean;
}) {
  const [tab, setTab] = useState(0),
    [query, filter] = useState(""),
    [ip, edit] = useState("");
  const lists = discoveryLists(
    devices,
    nearby,
    st?.devices ?? {},
    st?.found ?? {},
    query,
  );
  const privateTab = tab === 1;
  useTailRefresh(privateTab);
  const peers = st?.tail.peers ?? {};
  lists.splice(1, 0, privateDevices(peers, st?.devices ?? {}, query));
  const names = ["局域网设备", "私有网络", "我的设备", "收藏"];
  const name = (x: string) =>
    st?.devices[x]?.name || st?.found[x] || peers[x]?.name || x;

  const rows = lists[tab];
  const scanning = !st || st.scanning;
  return (
    <main className="discovery">
      <header className="location">
        <button
          onClick={() => {
            if (privateTab) {
              void call("tail_refresh");
              return;
            }
            setTab(0);
            filter("");
            refresh();
          }}
          disabled={!privateTab && scanning}
          title={privateTab ? "刷新私有网络" : "刷新局域网"}
          aria-label={privateTab ? "刷新私有网络" : "刷新局域网"}
        >
          <RefreshCw className={scanning ? "spin" : ""} />
        </button>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const address = ip.trim();
            if (address && !pending) connect(address);
          }}
        >
          <input
            key={String(manual)}
            autoFocus={manual}
            aria-label="局域网 IP、Tailscale IP 或设备名称"
            placeholder="输入设备名称或 IP，按回车连接"
            enterKeyHint="go"
            value={ip}
            onChange={(e) => edit(e.target.value)}
          />
        </form>
      </header>
      <div className="results">
        <div className="titleline">
          <h1>{privateTab ? "私有网络" : "局域网扫描"}</h1>
          {privateTab ? (
            <small role="status">
              Tailscale · {tailLabels[st?.tail.status ?? "Checking"]} ·
              在线不代表已开启共享
            </small>
          ) : (
            <small role="status">
              <i className={scanning || st.browsing ? "lit" : ""} />
              {scanning
                ? "正在扫描…"
                : st.browsing
                  ? "已发现 " + nearby.length + " 台"
                  : "发现服务异常，稍后自动重试"}
            </small>
          )}
        </div>
        <div className="switcher">
          {names.map((text, i) => (
            <button
              key={text}
              aria-pressed={tab === i}
              onClick={() => {
                setTab(i);
                filter("");
              }}
            >
              {[<Wifi />, <Network />, <Monitor />, <Star />][i]}
              {text}
              <span>{lists[i].length}</span>
            </button>
          ))}
          <span className="fill" />
          <div className="search">
            <Search />
            <input
              type="search"
              aria-label="搜索设备"
              placeholder="搜索名称或 IP"
              value={query}
              onChange={(e) => filter(e.target.value)}
            />
          </div>
        </div>
        {rows.map((x) => (
          <button
            title={name(x) === x ? x : name(x) + " · " + x}
            className="peer"
            key={x}
            disabled={!!pending}
            onClick={() => connect(x)}
          >
            <Monitor />
            <strong>{name(x)}</strong>
            {name(x) !== x && <small>{x}</small>}
            <span className="fill" />
            {st?.connected.includes(x) ? (
              <small className="online">已连接</small>
            ) : peers[x] ? (
              <small>
                {peers[x].os} ·{" "}
                {peers[x].online === null
                  ? "未知"
                  : peers[x].online
                    ? "在线"
                    : "离线"}
              </small>
            ) : st?.found[x] ? (
              <small>
                <i className="lit" />
                已发现
              </small>
            ) : (
              <small>未发现</small>
            )}
            <span className="connect-label">
              {pending === x ? "连接中…" : "连接"}
            </span>
            <ArrowRight />
          </button>
        ))}
        {!rows.length && (
          <div className="empty">
            <div
              className={"radar " + (scanning ? "scanning" : "")}
              aria-hidden="true"
            >
              <span>
                <Radio />
              </span>
              <Laptop />
              <Monitor />
            </div>
            <h2>
              {query
                ? "未找到匹配的设备"
                : privateTab
                  ? "暂无 Tailscale 设备"
                  : tab === 3
                    ? "还没有收藏设备"
                    : tab === 2
                      ? "暂无已保存的设备"
                      : scanning
                        ? "正在扫描局域网…"
                        : "暂未发现设备"}
            </h2>
            <p>
              {query
                ? "试试其他设备名称或 IP 地址。"
                : privateTab
                  ? "请确认两台电脑在同一 Tailscale 网络中。"
                  : tab === 3
                    ? "在设置的「我的设备」中勾选收藏并置顶。"
                    : tab === 2
                      ? "首次配对后，设备会自动保存。"
                      : "请在同一局域网的另一台电脑上打开 WantDesk，选择「允许远程控制」。"}
            </p>
            {query ? (
              <button className="outline" onClick={() => filter("")}>
                <X />
                清除搜索
              </button>
            ) : privateTab ? (
              <button className="outline" onClick={settings}>
                <Network />
                设置私有网络
              </button>
            ) : tab === 3 ? (
              <button className="outline" onClick={settings}>
                <Settings2 />
                管理设备
              </button>
            ) : tab === 2 ? (
              <button className="outline" onClick={() => setTab(0)}>
                <Wifi />
                查看局域网设备
              </button>
            ) : (
              <button
                className="outline"
                onClick={() =>
                  document
                    .querySelector<HTMLInputElement>(".location input")
                    ?.focus()
                }
              >
                手动输入 IP <ArrowRight />
              </button>
            )}
          </div>
        )}
      </div>
      <footer className="row">
        <Laptop />
        本机地址 <span>{st?.local.join("  ·  ") || "暂无局域网地址"}</span>
        <button className="sharing" onClick={switchMode}>
          <Share2 />
          <span>控制端 · 切换模式</span>
        </button>
      </footer>
    </main>
  );
}
