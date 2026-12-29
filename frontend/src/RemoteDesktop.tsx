import { clipboardSync, pasteShortcut } from "./clipboard";
import { ClipboardCopy, ClipboardPaste, Files, RefreshCw } from "lucide-react";
import { useFileDrag } from "./fileDrag";
import type { Transfer } from "./fileTransfer";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { call, input, Session } from "./api";

import {
  adaptivePolicy,
  outside,
  dragAction,
  pixel,
  wheelSteps,
  inputQueue,
  videoRequest,
  frameInterval,
} from "./video";
const presets: Record<string, number[]> = {
  自动: [1080, 0, 78],
  节能: [720, 15, 55],
  流畅: [720, 60, 65],
  均衡: [1080, 30, 78],
  高清: [1080, 60, 85],
  原画: [2160, 0, 90],
};
type Meta = {
  captureMs?: number;
  queueMs?: number;
  sendMs?: number;
  fallback?: string;
  avc?: boolean;
  pixels: number[];
  token: string;
  rtt: number;
  unchanged: boolean;
};
export function RemoteDesktop({
  session,
  transfer,
  manual,
}: {
  session: Session;
  transfer: Transfer;
  manual: boolean;
}) {
  const { id, displays } = session;
  const canvas = useRef<HTMLCanvasElement>(null),
    meta = useRef<Meta | null>(null);
  const prefs = "video/" + session.pin;
  const [avc, hardware] = useState(false),
    [reload, restart] = useState(0);
  const [raw, setRaw] = useState(false);
  const [stats, setStats] = useState(["正在连接画面…"]),
    [error, setError] = useState(""),
    [index, setIndex] = useState(() =>
      Math.min(
        Math.max(0, displays.length - 1),
        Number(sessionStorage.getItem(prefs + "/index")) || 0,
      ),
    );
  const [[size, fps, quality], set] = useState<number[]>(
    () => JSON.parse(sessionStorage.getItem(prefs) || "null") || presets.均衡,
  );
  const drag = useFileDrag(
    id,
    manual && !!session.info.file_drag,
    index,
    transfer,
  );
  const proxy = useRef<HTMLTextAreaElement>(null),
    held = useRef<{ id: number; button: string } | null>(null),
    wheel = useRef(0),
    wake = useRef(() => {}),
    motion = useRef(0);
  const enqueue = useRef(inputQueue((e) => setError(String(e)))).current;
  const sync = useRef<ReturnType<typeof clipboardSync> | null>(null);
  const [confirmSync, askSync] = useState(false);
  const [enabled, enable] = useState(false);
  const [syncError, reportSync] = useState("");
  const { grant, clipboard_sync } = session.info;
  const allowed =
    clipboard_sync &&
    grant.control &&
    grant.clip &&
    grant.clip_sync &&
    !grant.temporary;
  useEffect(() => {
    if (!manual) askSync(false);
    if (!enabled || !manual || !allowed || syncError) return;
    const key = crypto.randomUUID();
    const task = clipboardSync(
      (start) => call<boolean>("clipboard_sync", { id, key, start }),
      () =>
        void call("clipboard_sync", { id, key, stop: true }).catch(() => {}),
      reportSync,
    );
    sync.current = task;
    return () => {
      task.stop();
      sync.current = null;
    };
  }, [id, enabled, manual, allowed, syncError]);
  function toggleSync(on: boolean) {
    askSync(false);
    sync.current?.stop();
    reportSync("");
    enable(on);
  }
  useEffect(() => {
    if (!manual) return;
    function release() {
      drag.clear();
      cancelAnimationFrame(motion.current);
      held.current = null;
      wheel.current = 0;
      void enqueue("release", () => input(id, "release"));
    }
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("blur", release);
      release();
    };
  }, [manual, id, index, size, fps, quality, avc, reload]);
  useEffect(() => {
    sessionStorage.setItem(prefs, JSON.stringify([size, fps, quality]));
    sessionStorage.setItem(prefs + "/index", String(index));
    const auto = size === 1080 && fps === 0 && quality === 78;
    const tune = adaptivePolicy();
    let policy = { level: 1, throughput: 0 },
      renderMs = 0,
      drops = 0,
      requests = 0,
      waited = 0,
      failures = 0;
    let output: VideoFrame | undefined, decoder: VideoDecoder | undefined;
    async function decode(blob: Blob) {
      decoder ??= new VideoDecoder({
        output: (frame) => {
          if (closed) frame.close();
          else output = frame;
        },
        error: () => {
          if (!closed) hardware(false);
        },
      });
      if (decoder.state === "unconfigured")
        decoder.configure({
          codec: "avc1.42E033",
          hardwareAcceleration: "prefer-hardware",
          optimizeForLatency: true,
        });
      decoder.decode(
        new EncodedVideoChunk({
          type: "key",
          timestamp: Math.round(performance.now() * 1000),
          data: await blob.arrayBuffer(),
        }),
      );
      await decoder.flush();
      const frame = output;
      output = undefined;
      if (!frame) throw Error("H.264 解码失败");
      try {
        return await createImageBitmap(frame);
      } finally {
        frame.close();
      }
    }
    const opened = performance.now();
    let firstFrame = 0;
    setStats(["正在连接画面…"]);
    let closed = false,
      decoding = false,
      cached = false,
      sharp = false,
      still = 0,
      count = 0,
      total = 0,
      last = performance.now(),
      timer = 0;
    let pending: { blob: Blob; m: Meta } | undefined;
    meta.current = null;
    wake.current = () => {
      sharp = false;
      if (still >= 10 && timer) {
        clearTimeout(timer);
        still = 0;
        void next();
      }
    };
    setError("");
    async function draw() {
      if (decoding) return;
      decoding = true;
      try {
        while (pending && !closed) {
          const { blob, m } = pending;
          pending = undefined;
          const decodeStart = performance.now();
          const bitmap = m.avc
            ? await decode(blob)
            : await createImageBitmap(blob);
          await new Promise(requestAnimationFrame);
          const node = canvas.current;
          if (!closed && node) {
            if (node.width !== bitmap.width || node.height !== bitmap.height) {
              node.width = bitmap.width;
              node.height = bitmap.height;
            }
            node.getContext("2d")!.drawImage(bitmap, 0, 0);
            if (!firstFrame)
              firstFrame = Math.round(performance.now() - opened);
            meta.current = m;
            renderMs += performance.now() - decodeStart;
            count++;
          }
          bitmap.close();
        }
      } catch (e) {
        cached = false;
        if (avc && !closed) hardware(false);
        setError(String(e));
      } finally {
        decoding = false;
      }
    }
    async function next() {
      if (closed) return;
      timer = 0;
      const before = performance.now();
      try {
        const [height, rate, jpeg] = auto
          ? [presets.节能, presets.均衡, presets.高清][policy.level]
          : [size, fps, quality];
        const buf = await videoRequest(id, () =>
          invoke<ArrayBuffer>("frame", {
            id,
            settings: {
              size: height,
              fps: rate || 60,
              quality: auto && sharp ? Math.max(jpeg, 85) : jpeg,
              cached,
              avc,
            },
          }),
        );
        if (closed) return;
        const bytes = new Uint8Array(buf),
          i = bytes.indexOf(10);
        const m: Meta = JSON.parse(
          new TextDecoder().decode(bytes.subarray(0, i)),
        );
        if (failures) {
          failures = 0;
          setError("");
        }
        if (avc && !m.avc) {
          hardware(false);
          return;
        }
        requests++;
        waited += performance.now() - before;
        total += bytes.length;
        if (!m.unchanged) {
          if (sharp && still === 0) sharp = false;
          still = 0;
          cached = true;
          if (pending) drops++;
          pending = {
            m,
            blob: new Blob([bytes.subarray(i + 1)], {
              type: m.avc ? "video/h264" : "image/jpeg",
            }),
          };
          void draw();
        } else {
          still++;
          if (still >= 10 && auto && !avc) sharp = true;
          if (meta.current && meta.current.token !== m.token) cached = false;
        }
        const now = performance.now(),
          elapsed = now - last;
        if (elapsed >= 1000) {
          if (auto)
            policy = tune(
              m.rtt,
              drops,
              waited / requests,
              still,
              renderMs / Math.max(count, 1),
              total,
              elapsed,
            );
          drops = requests = waited = renderMs = 0;
          const metrics = [
            m.avc ? "H.264" : "JPEG",
            `${height}p 上限`,
            `${Math.round((count * 1000) / elapsed)} FPS`,
            `${m.rtt} ms RTT`,
            `${((total * 0.008) / elapsed).toFixed(1)} Mbps`,
            `首帧 ${firstFrame} ms`,
          ];
          if (m.captureMs != null)
            metrics.push(
              `采集 ${m.captureMs} ms`,
              `输入排队 ${m.queueMs} ms`,
              `发送 ${m.sendMs} ms`,
            );
          if (m.fallback) metrics.push(m.fallback);
          setStats(metrics);
          total = count = 0;
          last = now;
        }

        timer = window.setTimeout(
          next,
          Math.max(0, frameInterval(rate, m.rtt, still) - (now - before)),
        );
      } catch (e) {
        if (!closed) {
          meta.current = null;
          cached = false;
          pending = undefined;
          setError(String(e));
          if (++failures <= 3)
            timer = window.setTimeout(next, 500 * 2 ** (failures - 1));
          void videoRequest(id, () => input(id, "pause_video")).catch(() => {});
        }
      }
    }
    videoRequest(id, () => input(id, "select_display", { index }))
      .then(next)
      .catch((e) => setError(String(e)));
    return () => {
      closed = true;
      wake.current = () => {};
      if (decoder && decoder.state !== "closed") decoder.close();
      output?.close();
      clearTimeout(timer);
      void videoRequest(id, () => input(id, "pause_video")).catch(() => {});
    };
  }, [id, size, fps, quality, index, avc, reload]);
  function send(op: string, args: object, paste = false) {
    if (!manual || !meta.current) return;
    wake.current();
    const token = meta.current.token;
    const task = sync.current;
    void enqueue(op, async () => {
      try {
        if (
          paste &&
          enabled &&
          (!task || !(await task.flush()) || sync.current !== task)
        )
          return;
        await input(id, op, { ...args, token });
      } catch (e) {
        if (op === "up" || op === "down") await input(id, "release");
        throw e;
      }
    });
  }
  function point(
    e:
      | React.PointerEvent<HTMLCanvasElement>
      | React.DragEvent<HTMLCanvasElement>,
  ) {
    const r = e.currentTarget.getBoundingClientRect(),
      [w, h] = meta.current?.pixels ?? [1, 1];
    return {
      x: pixel((e.clientX - r.left) / r.width, w),
      y: pixel((e.clientY - r.top) / r.height, h),
    };
  }
  function cancelPointer() {
    cancelAnimationFrame(motion.current);
    if (held.current) {
      held.current = null;
      void enqueue("release", () => input(id, "release"));
    }
  }
  return (
    <div className="video">
      <div className="row controls">
        {manual && (
          <label>
            <input
              type="checkbox"
              checked={raw}
              onChange={(e) => setRaw(e.target.checked)}
            />
            原始键
          </label>
        )}
        {(manual || enabled) && (
          <label className="clipboard-sync">
            <input
              type="checkbox"
              checked={enabled}
              disabled={!allowed || !manual}
              onChange={(e) =>
                e.target.checked ? askSync(true) : toggleSync(false)
              }
            />
            剪贴板同步 ·{" "}
            {!clipboard_sync
              ? "需升级被控端"
              : !allowed
                ? "未授权"
                : !enabled
                  ? "已关闭"
                  : !manual
                    ? "已暂停"
                    : syncError
                      ? "异常"
                      : "同步中"}
          </label>
        )}
        {manual && confirmSync && (
          <div className="row">
            同步会双向覆盖剪贴板文本，可能包含密码。仅在信任对方时开启。
            <button onClick={() => toggleSync(true)}>开启同步</button>
            <button onClick={() => askSync(false)}>取消</button>
          </div>
        )}
        {enabled && syncError && (
          <small role="alert">
            已阻止快捷键粘贴，请关闭同步后手动操作或重新开启。{syncError}
          </small>
        )}
        {manual &&
          session.info.grant.clip &&
          [true, false].map((send) => (
            <button
              key={String(send)}
              onClick={() => {
                toggleSync(false);
                void call("clipboard", { id, send }).catch((e) =>
                  setError(String(e)),
                );
              }}
            >
              {send ? <ClipboardCopy /> : <ClipboardPaste />}
              {send ? "发送剪贴板" : "接收剪贴板"}
            </button>
          ))}
        {session.info.os === "macos" && typeof VideoDecoder !== "undefined" && (
          <label title="实验性硬件编码，失败时回退 JPEG">
            <input
              type="checkbox"
              checked={avc}
              onChange={(e) => hardware(e.target.checked)}
            />
            H.264
          </label>
        )}
        <select
          aria-label="显示器"
          value={index}
          onChange={(e) => setIndex(+e.target.value)}
        >
          {displays.map((d, i) => (
            <option key={i} value={i}>
              {d.name || "显示器 " + (i + 1)}
            </option>
          ))}
        </select>
        <select
          aria-label="画质"
          value={
            Object.keys(presets).find(
              (k) => presets[k].join() === [size, fps, quality].join(),
            ) || ""
          }
          onChange={(e) => set(presets[e.target.value])}
        >
          <option value="" disabled>
            自定义
          </option>
          {Object.keys(presets).map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
        <select
          aria-label="帧率"
          value={fps}
          onChange={(e) => set([size, +e.target.value, quality])}
        >
          {[0, 15, 30, 60].map((v) => (
            <option value={v} key={v}>
              {v ? v + " FPS" : "自动"}
            </option>
          ))}
        </select>
        <select
          aria-label="JPEG 质量"
          value={quality}
          onChange={(e) => set([size, fps, +e.target.value])}
        >
          {[55, 65, 78, 85, 90].map((v) => (
            <option key={v} value={v}>
              JPEG {v}
            </option>
          ))}
        </select>
      </div>
      <div className="screen">
        {drag.hint && <div className="dragHint">{drag.hint}</div>}
        {drag.handle && (
          <button
            className="dragHandle"
            onPointerDown={(e) => {
              e.preventDefault();
              if (drag.handle) void drag.start(drag.handle);
            }}
          >
            <Files />
            拖出 {drag.handle.items.length} 个文件
          </button>
        )}
        {(drag.result || transfer.message) && (
          <div className="dragStatus">
            {transfer.busy ? transfer.message : drag.result || transfer.message}
            {(transfer.busy || drag.active) && (
              <button
                onClick={() => {
                  if (drag.active) drag.cancel();
                  else transfer.cancel.current = true;
                }}
              >
                取消
              </button>
            )}
          </div>
        )}
        <canvas
          ref={canvas}
          onDragOver={(e) => {
            if (meta.current)
              drag.over(e, { ...point(e), token: meta.current.token });
          }}
          onDragLeave={drag.leave}
          onDrop={(e) => {
            e.preventDefault();
            if (meta.current)
              void drag.drop(e, { ...point(e), token: meta.current.token });
          }}
          style={{ touchAction: manual ? "none" : "auto" }}
          onContextMenu={(e) => e.preventDefault()}
          onPointerDown={(e) => {
            if (!manual || !meta.current || held.current) return;
            e.preventDefault();
            proxy.current?.focus({ preventScroll: true });
            cancelAnimationFrame(motion.current);
            e.currentTarget.setPointerCapture(e.pointerId);
            const button =
              e.button === 2 ? "right" : e.button === 1 ? "middle" : "left";
            held.current = { id: e.pointerId, button };
            send("down", { ...point(e), button });
            if (button === "left")
              drag.begin({ ...point(e), token: meta.current.token });
          }}
          onPointerMove={(e) => {
            if (!manual || !e.isPrimary) return;
            const source = drag.candidate.current;
            const action = dragAction(
              held.current?.button,
              outside(
                e.currentTarget.getBoundingClientRect(),
                e.clientX,
                e.clientY,
              ),
              drag.probing.current,
              !!source,
            );
            if (action === "wait") {
              cancelAnimationFrame(motion.current);
              return;
            }
            if (action === "export" && source) {
              held.current = null;
              cancelAnimationFrame(motion.current);
              drag.clear();
              e.currentTarget.releasePointerCapture(e.pointerId);
              void enqueue("release", async () => {
                try {
                  await input(id, "press_key", { key: "escape" });
                } finally {
                  await input(id, "release");
                }
                void drag.start(source);
              });
              return;
            }
            const pos = point(e);
            cancelAnimationFrame(motion.current);
            motion.current = requestAnimationFrame(() =>
              send("mouse_move", pos),
            );
          }}
          onPointerUp={(e) => {
            if (held.current?.id !== e.pointerId) return;
            cancelAnimationFrame(motion.current);
            const { button } = held.current;
            held.current = null;
            if (
              button === "left" &&
              (drag.probing.current || drag.candidate.current) &&
              outside(
                e.currentTarget.getBoundingClientRect(),
                e.clientX,
                e.clientY,
              )
            ) {
              void enqueue("release", async () => {
                try {
                  await input(id, "press_key", { key: "escape" });
                } finally {
                  await input(id, "release");
                }
              });
              return;
            }
            if (meta.current) send("up", { ...point(e), button });
            else void enqueue("release", () => input(id, "release"));
          }}
          onPointerCancel={cancelPointer}
          onLostPointerCapture={cancelPointer}
          onWheel={(e) => {
            const { steps, rest } = wheelSteps(
              wheel.current,
              e.deltaY,
              e.deltaMode,
            );
            wheel.current = rest;
            if (steps) send("scroll", { delta: steps });
          }}
        />
        {manual && (
          <textarea
            ref={proxy}
            aria-label="远程键盘"
            autoComplete="off"
            autoCorrect="off"
            spellCheck={false}
            style={{
              position: "fixed",
              left: 0,
              bottom: 0,
              width: 1,
              height: 1,
              opacity: 0,
              pointerEvents: "none",
            }}
            onBlur={cancelPointer}
            onCompositionEnd={(e) => {
              if (e.data) send("type_text", { text: e.data });
              e.currentTarget.value = "";
            }}
            onInput={(e) => {
              if (!(e.nativeEvent as InputEvent).isComposing)
                e.currentTarget.value = "";
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                drag.clear();
                drag.cancel();
              }
              if (
                e.defaultPrevented ||
                !manual ||
                e.nativeEvent.isComposing ||
                e.keyCode === 229 ||
                e.key === "Dead" ||
                ["Meta", "Control", "Shift", "Alt"].includes(e.key)
              )
                return;
              e.preventDefault();
              const keys = [
                e.metaKey && (raw ? "meta" : "primary"),
                e.ctrlKey && "ctrl",
                e.altKey && "alt",
                e.shiftKey && "shift",
              ].filter(Boolean);
              if (keys.length)
                send(
                  "hotkey",
                  { keys: [...keys, e.key] },
                  pasteShortcut(e.key, keys as string[]),
                );
              else if (e.key.length === 1) send("type_text", { text: e.key });
              else send("press_key", { key: e.key });
            }}
          />
        )}
      </div>
      <small>
        {error ||
          stats.map((metric, index) => <span key={index}>{metric}</span>)}
        {error && (
          <button onClick={() => restart((v) => v + 1)}>
            <RefreshCw />
            重新加载画面
          </button>
        )}
      </small>
    </div>
  );
}
