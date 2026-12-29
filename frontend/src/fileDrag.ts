import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { call } from "./api";
import type { Transfer } from "./fileTransfer";

type Source = { source: string; items: { name: string; size: number }[] };
type Point = { x: number; y: number; token: string };
type Target = { label: string; targetId: string };
type Progress = { source: string; index: number; bytes: number; size: number };
export function useFileDrag(
  id: string,
  enabled: boolean,
  index: number,
  transfer: Transfer,
) {
  const [hint, setHint] = useState(""),
    [result, show] = useState(""),
    [handle, setHandle] = useState<Source>(),
    [active, setActive] = useState("");
  const probing = useRef(false),
    generation = useRef(0),
    candidate = useRef<Source | undefined>(undefined),
    last = useRef(0),
    pending = useRef(false),
    hover = useRef(0);
  const available = enabled && !transfer.busy && !active;
  const probe = (action: string, p: Point) =>
    call<Target>("file", { id, action, ...p });
  function clear() {
    generation.current++;
    hover.current++;
    probing.current = false;
    candidate.current = undefined;
    setHandle(undefined);
    setHint("");
  }
  useEffect(() => {
    clear();
    show("");
    return () => {
      generation.current++;
      hover.current++;
    };
  }, [enabled, id, index]);
  const exporting = useRef("");
  useEffect(
    () => () => {
      if (exporting.current)
        void call("file", {
          id,
          action: "drag_cancel",
          source: exporting.current,
        }).catch(() => {});
    },
    [enabled, index, id],
  );
  useEffect(() => {
    if (!handle) return;
    const timer = setTimeout(clear, 85000);
    return () => clearTimeout(timer);
  }, [handle]);
  function begin(p: Point) {
    clear();
    if (!available) return;
    const seq = generation.current;
    probing.current = true;
    void call<Source>("file", { id, action: "drag_probe", ...p })
      .then((source) => {
        if (seq === generation.current && source.items?.length) {
          candidate.current = source;
          setHandle(source);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (seq === generation.current) probing.current = false;
      });
  }
  async function start(source: Source) {
    clear();
    exporting.current = source.source;
    setActive(source.source);
    show("放到本机文件夹后，请在被控端确认");
    try {
      const progress = new Channel<Progress>();
      progress.onmessage = (p) =>
        show(
          "正在拖出 · 第 " +
            (p.index + 1) +
            " 个文件 · " +
            (p.size ? Math.floor((p.bytes / p.size) * 100) : 100) +
            "%",
        );
      await invoke("native_drag", { q: { id, ...source }, progress });
      show("拖出完成");
    } catch (e) {
      show(String(e));
    } finally {
      exporting.current = "";
      setActive("");
    }
  }
  function over(e: React.DragEvent, p: Point) {
    if (!e.dataTransfer.types.includes("Files")) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = available ? "copy" : "none";
    if (!available || pending.current || Date.now() - last.current < 160)
      return;
    const seq = ++hover.current;
    last.current = Date.now();
    pending.current = true;
    void probe("drop_probe", p)
      .then((t) => {
        if (seq === hover.current) setHint("复制到 " + t.label);
      })
      .catch(() => {
        if (seq === hover.current)
          setHint("无法识别此位置，请使用文件传输面板");
      })
      .finally(() => (pending.current = false));
  }
  async function drop(e: React.DragEvent, p: Point) {
    e.preventDefault();
    clear();
    if (!available) {
      show(enabled ? "传输进行中" : "请确认两端版本和文件权限，并接管画面");
      return;
    }
    if (
      Array.from(e.dataTransfer.items).some(
        (i) => i.webkitGetAsEntry?.()?.isDirectory,
      )
    ) {
      show("仅支持普通文件");
      return;
    }
    const files = Array.from(e.dataTransfer.files),
      seq = generation.current;
    try {
      const t = await probe("drop_probe", p);
      if (!t.targetId) throw Error();
      if (seq === generation.current) {
        show("");
        await transfer.send(files, t.targetId);
      }
    } catch {
      show("无法识别此位置，可在文件传输面板发送至下载目录");
    }
  }
  return {
    hint,
    result,
    handle: available ? handle : undefined,
    active,
    candidate,
    probing,
    begin,
    start,
    over,
    drop,
    clear,
    leave() {
      hover.current++;
      setHint("");
    },
    cancel() {
      if (active)
        void call("file", { id, action: "drag_cancel", source: active }).catch(
          () => {},
        );
    },
  };
}
