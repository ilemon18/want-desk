import { Reply } from "lucide-react";
import { useEffect, useState } from "react";
import { elapsedSeconds, formatAgentDuration } from "./agentDuration";
import { nextSelection, type Ask } from "./agentTools";
export function Clock({ start }: { start: number }) {
  const [seconds, set] = useState(() => elapsedSeconds(start));
  useEffect(() => {
    const timer = setInterval(() => set(elapsedSeconds(start)), 1000);
    return () => clearInterval(timer);
  }, [start]);
  return <>{formatAgentDuration(seconds)}</>;
}
export function Decision({
  ask,
  reply,
}: {
  ask: Ask;
  reply: (answer: string) => void;
}) {
  const [selected, set] = useState<number[]>([]),
    [other, edit] = useState("");
  return (
    <div className="decision">
      <strong>{ask.header}</strong>
      <p>{ask.question}</p>
      {ask.options.map((option, i) => (
        <label key={i}>
          <input
            type={ask.multiSelect ? "checkbox" : "radio"}
            checked={selected.includes(i)}
            onChange={() => set(nextSelection(selected, i, ask.multiSelect))}
          />
          {option.label}
          <small>{option.description}</small>
        </label>
      ))}
      <input
        placeholder="自定义回答"
        value={other}
        onChange={(e) => edit(e.target.value)}
      />
      <button
        disabled={!selected.length && !other.trim()}
        onClick={() =>
          reply(
            [...selected.map((i) => ask.options[i].label), other.trim()]
              .filter(Boolean)
              .join("，"),
          )
        }
      >
        <Reply />
        填入回复
      </button>
    </div>
  );
}
export type Attachment = { name: string; image?: string; text?: string };
export async function attachment(file: File): Promise<Attachment> {
  if (["image/png", "image/jpeg"].includes(file.type)) {
    if (file.size > 2 * 1024 * 1024) throw Error("图片上限 2 MiB");
    const image = await new Promise<string>((ok, no) => {
      const reader = new FileReader();
      reader.onload = () => ok(String(reader.result));
      reader.onerror = () => no(Error("读取失败"));
      reader.readAsDataURL(file);
    });
    return { name: file.name, image };
  }
  if (
    file.size > 32768 ||
    !(/\.(txt|md|json|log|csv)$/i.test(file.name) || file.type === "text/plain")
  )
    throw Error("请选择 32 KiB 内的文本或 2 MiB 内的 PNG、JPEG");
  return { name: file.name, text: await file.text() };
}
