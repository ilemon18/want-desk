import { useTransfer } from "./fileTransfer";
import { AutomationSettings, LocalPlugins } from "./AutomationSettings";
import { startStatusSync } from "./statusSync";
import { TailscaleSettings } from "./TailscaleSettings";
import { RolePicker } from "./RolePicker";
import { Receiver } from "./Receiver";
import logo from "../../icons/logo.svg";
import { DiagnosticLog } from "./DiagnosticLog";
import { retryAfter, type Retry } from "./recovery";
import {
  Files,
  Editor,
  Wake,
  Diagnostics,
  labels as grantLabels,
} from "./Controls";
import { tasks, TaskCenter, notify } from "./TaskCenter";
import {
  Hand,
  Star,
  RotateCcw,
  RefreshCw,
  Play,
  PanelTopClose,
  Eye,
  ShieldCheck,
  Check,
  Share2,
  Trash2,
  Bot,
  Braces,
  Laptop,
  MousePointer2,
  SlidersHorizontal,
  History,
  Download,
  ListChecks,
} from "lucide-react";
import { useEffect, useState, useRef } from "react";
import { createRoot } from "react-dom/client";
import {
  Monitor,
  MonitorUp,
  PanelRight,
  Expand,
  Unplug,
  ShieldOff,
  Globe,
  PanelLeft,
  Plus,
  X,
  Settings2,
} from "lucide-react";
import { call, Session, Status } from "./api";
import { deviceLists } from "./devices";
import { RemoteDesktop } from "./RemoteDesktop";
import { AgentChat } from "./AgentChat";
import { Discovery } from "./Discovery";
import "./style.css";
function Workspace({
  reconnect,
  session,
  active,
  live,
  name,
}: {
  reconnect: () => void;
  session: Session;
  active: boolean;
  live: boolean;
  name: string;
}) {
  const [video, view] = useState(false),
    [manual, take] = useState(false),
    [busy, run] = useState(false),
    [full, expand] = useState(false);
  const { id, info, ip, displays } = session;
  const transfer = useTransfer(id);
  const screen = displays[0];
  function control() {
    if (busy) void call("stop", { id });
    take(!manual);
    view(true);
  }
  useEffect(() => {
    if (!live || !active) {
      expand(false);
      take(false);
    }
  }, [active, live]);
  useEffect(() => {
    if (!full) return;
    void call("fullscreen", { value: true }).catch(() => expand(false));
    function exit(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        expand(false);
      }
    }
    window.addEventListener("keydown", exit, true);
    return () => {
      window.removeEventListener("keydown", exit, true);
      void call("fullscreen", { value: false });
    };
  }, [full]);
  return (
    <main hidden={!active} className={full ? "full" : ""}>
      <section>
        <header>
          <Monitor />
          <strong title={name}>{name}</strong>
          {live && info.grant.files && <Files id={id} shared={transfer} />}
          <small className={live ? "online" : ""}>
            {live && <i className="lit" />}
            {live ? "已连接" : "已断开"}
          </small>
          <span className="fill" />
          {live && (
            <>
              {full && (
                <button className="error" onClick={() => call("emergency")}>
                  <ShieldOff />
                  停止所有连接
                </button>
              )}
              {video && (
                <button title="切换桌面模式" onClick={() => expand(!full)}>
                  {full ? <PanelRight /> : <Expand />}
                </button>
              )}
              <button
                title="断开连接"
                onClick={() => call("disconnect", { id })}
              >
                <Unplug />
              </button>
            </>
          )}
        </header>
        {live && video && active ? (
          <RemoteDesktop
            key={session.id}
            transfer={transfer}
            session={session}
            manual={manual && !busy}
          />
        ) : (
          <div className="center">
            <div className="hero">
              <MonitorUp size={44} strokeWidth={1.35} />
              {!live && (
                <button className="primary" onClick={reconnect}>
                  <RefreshCw />
                  重新连接
                </button>
              )}
              <h2>{live ? "实时画面已收起" : "连接已断开"}</h2>
              <p>
                {info.os} · {ip}{" "}
                {screen && " · " + screen.width + " × " + screen.height}
              </p>
              {live && (
                <button className="primary" onClick={() => view(true)}>
                  <Play />
                  展开实时画面
                </button>
              )}
            </div>
          </div>
        )}
        {live && video && (
          <footer className="row">
            <button
              onClick={() => {
                view(false);
                take(false);
                expand(false);
              }}
            >
              <PanelTopClose />
              收起画面
            </button>
            <span className="fill" />
            {info.grant.control ? (
              <button className="primary" onClick={control}>
                {manual ? <Bot /> : <Hand />}
                {manual ? "交还 Agent" : busy ? "停止并接管" : "人工接管"}
              </button>
            ) : (
              <small>
                <Eye />
                仅观看
              </small>
            )}
          </footer>
        )}
      </section>
      <div hidden={full}>
        <AgentChat
          session={session}
          busy={busy}
          setBusy={run}
          manual={manual}
          live={live}
        />
      </div>
    </main>
  );
}
function Permission({
  p,
  viewOnly,
}: {
  viewOnly: boolean;
  p: NonNullable<Status["prompt"]>;
}) {
  const [grant, set] = useState(p.grant);
  const labels = { temporary: "访客 · 仅本次查看，不保存授权", ...grantLabels };
  function reply(allow: boolean) {
    void call("reply", {
      id: p.id,
      grant: {
        ...grant,
        write: grant.ai && grant.write,
        commands: grant.ai && grant.write && grant.commands,
        unattended_write: grant.ai && grant.write && grant.unattended_write,
      },
      allow,
    });
  }
  return (
    <div className="shade">
      <div role="dialog">
        <h3>
          <ShieldCheck />
          确认请求
        </h3>
        <pre>{p.title}</pre>
        {p.options && viewOnly && <p>辅助功能未开启，本次仅允许查看。</p>}
        {p.options &&
          Object.entries(labels)
            .filter(([k]) => !viewOnly || k === "temporary")
            .map(([k, v]) => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={
                    !!grant[k] && (!grant.temporary || k === "temporary")
                  }
                  disabled={
                    (grant.temporary && k !== "temporary") ||
                    (k === "clip_sync" && (!grant.control || !grant.clip)) ||
                    ((k === "write" || k === "browser") && !grant.ai) ||
                    ((k === "unattended_write" || k === "commands") &&
                      (!grant.ai || !grant.write))
                  }
                  onChange={(e) => {
                    const next = { ...grant, [k]: e.target.checked };
                    if (!next.control || !next.clip) next.clip_sync = false;
                    if (!next.ai) next.browser = next.write = false;
                    if (!next.write)
                      next.commands = next.unattended_write = false;
                    set(next);
                  }}
                />
                {v}
              </label>
            ))}
        <footer className="row">
          <button onClick={() => reply(false)}>
            <X />
            拒绝
          </button>
          <button className="primary" onClick={() => reply(true)}>
            <Check />
            允许
          </button>
        </footer>
      </div>
    </div>
  );
}
type Settings = {
  browserChannels: string[];
  cuaVersion: string;
  cuaInstalled: boolean;
  login: boolean | null;
  log: string[];
  config: object;
};

function App() {
  const [switching, setSwitching] = useState(false),
    [confirmSwitch, askSwitch] = useState(false);

  const [board, showBoard] = useState(false);
  const [recover, setRecover] = useState<Record<string, Retry>>({});
  function cancel(ip: string) {
    setRecover((old) => {
      const next = { ...old };
      delete next[ip];
      return next;
    });
  }

  const attempts = useRef(0);
  function status(next: Status) {
    setStatus((previous) =>
      previous && previous.epoch > next.epoch ? previous : next,
    );
  }
  const [st, setStatus] = useState<Status>(),
    [sessions, set] = useState<Session[]>([]),
    [active, select] = useState(""),
    [compact, collapse] = useState(false),
    [manual, focusAddress] = useState(false),
    [pending, wait] = useState(""),
    [err, fail] = useState(""),
    [details, setDetails] = useState<Settings>(),
    [settings, show] = useState(false);
  useEffect(() => {
    let done = false,
      running = false,
      dirty = false;
    async function refresh() {
      if (done) return;
      if (running) {
        dirty = true;
        return;
      }
      running = true;
      try {
        const value = await call<Status>("status");
        if (!done) status(value);
      } catch (e) {
        fail(String(e));
      } finally {
        running = false;
        if (dirty) {
          dirty = false;
          void refresh();
        }
      }
    }
    startStatusSync(refresh);
    const timer = setInterval(refresh, 15000);
    window.addEventListener("focus", refresh);
    return () => {
      done = true;
      clearInterval(timer);
      window.removeEventListener("focus", refresh);
    };
  }, []);
  useEffect(() => {
    if (!st) return;
    for (const id of st.retry) {
      const d = sessions.find((x) => x.id === id);
      if (d) setRecover((old) => ({ ...old, [d.ip]: retryAfter(st.epoch)! }));
    }
  }, [st]);
  useEffect(() => {
    if (st?.role !== "controller" || pending || switching) return;
    let next = Infinity;
    for (const [ip, r] of Object.entries(recover)) {
      const d = sessions.find((x) => x.ip === ip);
      if (
        !d ||
        r.epoch !== st.epoch ||
        st.live.includes(d.id) ||
        !st.devices[ip]
      ) {
        cancel(ip);
        continue;
      }
      if (Date.now() >= r.at) {
        void connect(ip, { ...r, pin: d.pin });
        return;
      }
      next = Math.min(next, r.at);
    }
    if (Number.isFinite(next)) {
      const timer = setTimeout(
        () => setRecover((old) => ({ ...old })),
        Math.max(0, next - Date.now()),
      );
      return () => clearTimeout(timer);
    }
  }, [st, recover, pending, sessions, switching]);
  useEffect(() => {
    if (st?.prompt) notify("有待确认的请求");
  }, [st?.prompt?.id]);
  async function connect(
    ip: string,
    retry?: { epoch: number; pin: string; attempt: number },
  ) {
    if (st?.role !== "controller" || switching) return;
    cancel(ip);
    const current = sessions.find(
      (d) => d.ip === ip && st?.live.includes(d.id),
    );
    if (current) {
      select(current.id);
      return;
    }
    if (!ip || pending) return;
    const attempt = ++attempts.current;
    wait(ip);
    fail("");
    try {
      const d = await call<Session>("connect", {
        ip,
        generation: st.epoch,
        epoch: retry?.epoch,
        pin: retry?.pin,
      });
      if (attempt !== attempts.current) return;
      set((old) => [...old.filter((x) => x.ip !== ip && x.pin !== d.pin), d]);
      status(await call<Status>("status"));
      if (attempt !== attempts.current) return;
      select((prev) =>
        !retry || sessions.find((x) => x.id === prev)?.ip === ip ? d.id : prev,
      );
    } catch (e) {
      if (attempt !== attempts.current) return;
      const next = retry && retryAfter(retry.epoch, retry.attempt + 1, e);
      if (next) {
        setRecover((old) => ({ ...old, [ip]: next }));
        return;
      }
      fail(String(e));
    } finally {
      if (attempt === attempts.current) wait("");
    }
  }
  useEffect(() => {
    document.documentElement.classList.toggle("dark", !!st?.dark);
  }, [st?.dark]);
  async function change(op: string, args: object = {}) {
    try {
      fail("");
      if (op !== "status") await call(op, args);
      status(await call<Status>("status"));
      if (op === "login") setDetails(await call<Settings>("settings"));
    } catch (e) {
      fail(String(e));
    }
  }
  const name = (ip: string) => st?.devices[ip]?.name || st?.found[ip] || ip;
  const saved = st?.devices ?? {};
  const { nearby, devices } = deviceLists(saved, st?.found ?? {});
  const runningTasks = [...tasks.values()].filter((t) => t.busy).length;
  const settingsStatus = [
    st?.update.action === "install" && "有更新",
    st?.incoming && (st.incoming.control ? "被控制中" : "被查看中"),
  ]
    .filter(Boolean)
    .join(" · ");
  function openSettings() {
    show(true);
    void call<Settings>("settings")
      .then(setDetails)
      .catch((e) => fail(String(e)));
  }
  function newConnection() {
    select("");
    focusAddress(true);
    document.querySelector<HTMLInputElement>(".location input")?.select();
  }
  async function choose(value: Status["role"]) {
    if (!st || switching) return;
    setSwitching(true);
    askSwitch(false);
    try {
      await call("role", { value, epoch: st.epoch });
      attempts.current++;
      set([]);
      select("");
      show(false);
      showBoard(false);
      setRecover({});
      focusAddress(false);
      wait("");
      fail("");
      status(await call<Status>("status"));
    } catch (e) {
      fail(String(e));
    } finally {
      setSwitching(false);
    }
  }
  function switchMode() {
    if (
      st?.incoming ||
      st?.live.length ||
      st?.aiConnected ||
      pending ||
      Object.values(recover).length ||
      [...tasks.values()].some((t) => t.busy || t.queue)
    )
      askSwitch(true);
    else void choose("unselected");
  }
  return (
    <>
      {!st && (
        <div className="mode-page" role="status">
          <strong>{err ? "无法读取设备状态" : "正在读取设备状态…"}</strong>
          <button onClick={() => window.location.reload()}>重新加载</button>
        </div>
      )}
      {st?.role === "unselected" && (
        <RolePicker choose={choose} busy={switching} />
      )}
      {st?.role === "receiver" && (
        <Receiver
          st={st}
          settings={openSettings}
          switchMode={switchMode}
          change={change}
        />
      )}
      {st?.role === "controller" && (
        <>
          <nav className={compact ? "compact" : ""}>
            <header>
              <span className="brand">
                <img src={logo} width="26" height="26" alt="" /> WantDesk
              </span>
              <button
                title={compact ? "展开侧栏" : "收起侧栏"}
                onClick={() => collapse(!compact)}
              >
                <PanelLeft />
              </button>
            </header>
            <div className="tabs">
              <button
                className={!active ? "selected" : ""}
                title="局域网扫描"
                onClick={() => {
                  focusAddress(false);
                  select("");
                }}
              >
                <Globe />
                <span>局域网扫描</span>
              </button>
              <button title="任务中心" onClick={() => showBoard(true)}>
                <ListChecks />
                <span>
                  任务中心{runningTasks > 0 && ` · ${runningTasks} 执行中`}
                </span>
              </button>
              {Object.keys(recover).map((ip) => (
                <button
                  key={ip}
                  title={`连接超时，取消重连 ${ip}`}
                  onClick={() => cancel(ip)}
                >
                  <RotateCcw />
                  <span>
                    取消重连 · {recover[ip].attempt + 1}/4
                    <br />
                    {ip}
                  </span>
                </button>
              ))}
              {devices.map((x) => {
                const session = sessions.find(
                  (d) => d.ip === x && st?.live.includes(d.id),
                );
                return (
                  <div
                    key={x}
                    className={
                      "tab " +
                      (session && session.id === active ? "selected" : "")
                    }
                  >
                    <button
                      title={name(x) === x ? x : name(x) + " · " + x}
                      onClick={() => connect(x)}
                    >
                      {saved[x]?.favorite ? <Star /> : <Monitor />}
                      <span>
                        {name(x)}
                        {session && tasks.get(session.id)?.busy
                          ? " · 执行中"
                          : ""}
                      </span>
                      {session && <i className="lit" />}
                    </button>
                    {session && !compact && (
                      <button
                        title="断开连接"
                        onClick={() => change("disconnect", { id: session.id })}
                      >
                        <X />
                      </button>
                    )}
                  </div>
                );
              })}
              <button className="add" title="新建连接" onClick={newConnection}>
                <Plus />
              </button>
            </div>
            <span className="fill" />
            <button
              title={settingsStatus ? "设置 · " + settingsStatus : "设置"}
              onClick={openSettings}
            >
              <Settings2 />
              <span>
                设置
                {settingsStatus && <small>{settingsStatus}</small>}
              </span>
            </button>
            <button
              title="停止所有连接"
              className="error"
              onClick={() => change("emergency")}
            >
              <ShieldOff />
              <span>停止所有连接</span>
            </button>
          </nav>
          {!active && (
            <Discovery
              st={st}
              nearby={nearby}
              devices={devices}
              pending={pending}
              connect={connect}
              switchMode={switchMode}
              settings={openSettings}
              manual={manual}
              refresh={() => change("rescan")}
            />
          )}
          {sessions.map((d) => (
            <Workspace
              key={d.id}
              reconnect={() => connect(d.ip)}
              session={d}
              live={!!st?.live.includes(d.id)}
              active={active === d.id}
              name={name(d.ip)}
            />
          ))}
          {board && (
            <TaskCenter
              close={() => showBoard(false)}
              name={name}
              open={(id) => {
                select(id);
                showBoard(false);
              }}
            />
          )}
        </>
      )}
      {!settings && (pending || err) && (
        <div role="status" className="toast">
          {pending ? "正在连接 " + pending : err}
          {!pending && (
            <button title="关闭" onClick={() => fail("")}>
              <X />
            </button>
          )}
        </div>
      )}
      {confirmSwitch && (
        <div className="shade">
          <div role="dialog" aria-label="切换模式">
            <h3>切换模式</h3>
            <p>切换模式将断开当前连接并停止相关任务。</p>
            <footer className="row">
              <button onClick={() => askSwitch(false)}>取消</button>
              <button className="primary" onClick={() => choose("unselected")}>
                确认切换
              </button>
            </footer>
          </div>
        </div>
      )}
      {settings && st && (
        <div className="shade">
          <div role="dialog" aria-label="设置" className="preferences">
            <div className="row">
              <h2 className="fill">
                <Settings2 />
                设置
              </h2>
              <button onClick={() => show(false)}>
                <Check />
                完成
              </button>
            </div>
            {err && <p className="error">{err}</p>}
            <Diagnostics st={st} />
            <DiagnosticLog />
            <TailscaleSettings st={st} change={change} />
            {st.role === "receiver" && (
              <>
                <h3>
                  <Share2 />
                  共享设置
                </h3>
                {st.filePeer && (
                  <Files key={st.filePeer} id={st.filePeer} host />
                )}
                <small>本机 · {st?.local.join(" / ")}</small>
                {Object.entries(st?.grants || {}).map(([id, g]) => (
                  <details key={id}>
                    <summary>
                      {id.slice(0, 10)} · {g.ai ? "AI" : "人工"}
                    </summary>
                    <Editor
                      key={JSON.stringify(g)}
                      id={id}
                      grant={g}
                      save={(grant) => change("grant", { id, grant })}
                    />
                    <p>
                      {g.control ? "允许键鼠" : "仅观看"} ·{" "}
                      {g.ai && g.write
                        ? g.unattended_write
                          ? "AI 自动操作"
                          : "AI 写入确认"
                        : "无 AI 写入"}
                    </p>
                    <button
                      className="error"
                      onClick={() =>
                        call("revoke", { id }).catch((e) => fail(String(e)))
                      }
                    >
                      <Unplug />
                      撤销并断开
                    </button>
                  </details>
                ))}
              </>
            )}
            {st.role === "controller" && (
              <>
                <h3>
                  <Monitor />
                  我的设备
                </h3>
                {Object.keys(saved).length === 0 && (
                  <small>首次配对后可在这里管理设备。</small>
                )}
                {Object.entries(saved).map(([id, d]) => (
                  <details key={id}>
                    <summary>
                      {name(id)}
                      {name(id) !== id && " · " + id}
                    </summary>
                    <Wake pin={d.pin} />
                    <small>
                      {st.found[id] ? "已发现" : "未发现"} · 最近连接{" "}
                      {new Date(d.recent * 1000).toLocaleString()}
                    </small>
                    <input
                      aria-label="设备名称"
                      defaultValue={d.name}
                      onBlur={(e) => {
                        if (e.target.value !== d.name)
                          void change("rename", { id, value: e.target.value });
                      }}
                    />
                    <label>
                      <input
                        type="checkbox"
                        checked={d.favorite}
                        onChange={(e) =>
                          change("favorite", { id, value: e.target.checked })
                        }
                      />
                      收藏并置顶
                    </label>
                    <label>
                      <input
                        type="checkbox"
                        checked={d.ai}
                        onChange={(e) =>
                          change("device_ai", { id, value: e.target.checked })
                        }
                      />
                      允许外部 MCP 访问此设备
                    </label>
                    <button
                      className="error"
                      onClick={() => (
                        localStorage.removeItem("wake/" + d.pin),
                        change("forget", { id })
                      )}
                    >
                      <Trash2 />
                      断开并移除本地记录
                    </button>
                  </details>
                ))}
                <h3>
                  <Bot />
                  AI 接入
                </h3>
                <label>
                  <input
                    type="checkbox"
                    checked={st.mcp}
                    onChange={(e) => change("mcp", { value: e.target.checked })}
                  />
                  允许本机 MCP 客户端连接
                </label>
                {details && (
                  <details>
                    <summary>
                      <Braces />
                      MCP 配置
                    </summary>
                    <textarea
                      readOnly
                      rows={7}
                      onFocus={(e) => e.target.select()}
                      value={JSON.stringify(details.config, null, 2)}
                    />
                  </details>
                )}
              </>
            )}
            {st.role === "receiver" && details && (
              <>
                <AutomationSettings
                  value={st.browser}
                  channels={details.browserChannels}
                  change={change}
                />
                <h3>
                  <Laptop />
                  本机 Agent
                </h3>
                <label>
                  <input
                    type="checkbox"
                    checked={st.delegation}
                    onChange={(e) =>
                      change("delegation", { value: e.target.checked })
                    }
                  />
                  接受已授权设备的 AI 任务委派
                </label>
                <small>
                  请先在本机安装并登录 Codex。断开连接后可更改此设置。
                </small>
                <small>
                  任务使用本机额度，目标和结果会发送给模型。每次委派和每组操作都需在本机确认。
                </small>
                <LocalPlugins value={st.plugins} change={change} />
                <h3>
                  <MousePointer2 />
                  内置 Cua Driver · {details.cuaVersion}
                </h3>
                <label>
                  <input
                    type="checkbox"
                    checked={st.cua}
                    disabled={!details.cuaInstalled && !st.cua}
                    onChange={(e) => change("cua", { value: e.target.checked })}
                  />
                  允许内置 Agent 按窗口读取和操作本机控件
                </label>
                <small>
                  {details.cuaInstalled
                    ? "沿用设备的 AI 权限，可操作后台窗口。断开连接后可更改设置。驱动随应用更新。"
                    : "未找到内置驱动，请更新或重新安装应用。"}
                </small>
              </>
            )}
            <h3>
              <SlidersHorizontal />
              通用
            </h3>
            {details && details.login !== null && (
              <label>
                <input
                  type="checkbox"
                  checked={details.login}
                  onChange={(e) => change("login", { value: e.target.checked })}
                />
                登录时启动
              </label>
            )}
            <label>
              <input
                type="checkbox"
                checked={st.dark}
                onChange={(e) => change("dark", { value: e.target.checked })}
              />
              深色外观
            </label>
            <small>紧急停止 · Ctrl + Shift + F12</small>
            <details>
              <summary>
                <History />
                连接记录
              </summary>
              {details?.log.map((line, i) => (
                <p key={i}>{line}</p>
              ))}
            </details>
            <h3>
              <Download />
              应用更新
            </h3>
            <p>{st.update.message}</p>
            {st.update.bound ? (
              <>
                <label>
                  <input
                    type="checkbox"
                    disabled={!st.update.auto}
                    checked={st.auto}
                    onChange={(e) =>
                      change("auto", { value: e.target.checked })
                    }
                  />
                  启动时和每 6 小时自动检查并下载更新，安装前询问
                </label>
                {st.update.action && (
                  <button
                    className="primary"
                    onClick={() =>
                      change("update", { action: st.update.action })
                    }
                  >
                    {st.update.action === "download" ? (
                      <Download />
                    ) : (
                      <RefreshCw />
                    )}
                    {st.update.action === "install"
                      ? "退出并安装更新"
                      : st.update.action === "download"
                        ? "下载更新"
                        : "检查更新"}
                  </button>
                )}
              </>
            ) : (
              <small>本地构建未绑定更新源</small>
            )}
          </div>
        </div>
      )}
      {st?.prompt && (
        <Permission
          viewOnly={st.permissions === 1}
          key={st.prompt.id}
          p={st.prompt}
        />
      )}
    </>
  );
}
function reportError() {
  void call("ui_error").catch(() => {});
}
window.addEventListener("error", reportError);
window.addEventListener("unhandledrejection", reportError);
createRoot(document.getElementById("root")!).render(<App />);
