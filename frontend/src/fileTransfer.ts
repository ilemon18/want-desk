import { invoke } from "@tauri-apps/api/core";
import { useRef, useState, useEffect } from "react";
import { call } from "./api";
export function useTransfer(id: string, host = false) {
  const locked = useRef(false);
  const [message, show] = useState(""),
    [busy, run] = useState(false);
  const cancel = useRef(false);
  useEffect(
    () => () => {
      cancel.current = true;
    },
    [],
  );
  async function send(files: File[], targetId?: string) {
    if (locked.current || !files.length) return;
    locked.current = true;
    cancel.current = false;
    run(true);
    let transfer = "";
    const push = (action: string, args: object = {}) =>
      call<{ binary?: number }>("file", {
        id,
        host,
        action,
        transfer,
        ...args,
      });
    try {
      for (const file of files) {
        transfer = crypto.getRandomValues(new Uint32Array(4)).join("-");
        show(file.name + " · 等待确认");
        const binary =
          (await push("offer", { name: file.name, size: file.size, targetId }))
            .binary === 1;
        const windowSize = binary ? 1048576 : 262144;
        const started = performance.now();
        let last = 0;
        const read = (offset: number) =>
          file.slice(offset, offset + windowSize).arrayBuffer();
        let ready: Promise<ArrayBuffer> | undefined;
        for (let i = 0; i < file.size; i += windowSize) {
          if (cancel.current) throw Error("已取消");
          const bytes = await (ready ?? read(i));
          if (!bytes.byteLength) throw Error("读取文件失败");
          if (i + windowSize < file.size) {
            ready = read(i + windowSize);
            // A failed send may leave this speculative read unconsumed.
            void ready.catch(() => {});
          }
          if (cancel.current) throw Error("已取消");
          await invoke("file_chunk", bytes, {
            headers: {
              "x-id": id,
              "x-host": host ? "1" : "0",
              "x-binary": binary ? "1" : "0",
              "x-transfer": transfer,
            },
          });
          const sent = i + bytes.byteLength;
          if (sent < file.size && performance.now() - last < 150) continue;
          last = performance.now();
          show(
            file.name +
              " · " +
              Math.floor((sent / file.size) * 100) +
              "% · " +
              (sent / (performance.now() - started) / 1000).toFixed(1) +
              " MB/s",
          );
        }
        if (cancel.current) throw Error("已取消");
        await push("finish");
      }
      show(files.length + " 个文件已送达");
    } catch (e) {
      show(String(e));
      await push("cancel").catch(() => {});
    } finally {
      locked.current = false;
      run(false);
    }
  }
  return { send, message, busy, cancel, show };
}
export type Transfer = ReturnType<typeof useTransfer>;
