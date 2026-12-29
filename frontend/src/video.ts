// Serialize display changes, frame requests and teardown across component remounts.
// Input and assistant commands do not join this queue.
const tails = new Map<string, Promise<void>>();
export function videoRequest<T>(
  id: string,
  request: () => Promise<T>,
): Promise<T> {
  const result = (tails.get(id) ?? Promise.resolve()).then(request);
  const done = result.then(
    () => {},
    () => {},
  );
  tails.set(id, done);
  void done.then(() => {
    if (tails.get(id) === done) tails.delete(id);
  });
  return result;
}
export function frameInterval(fps: number, rtt: number, still: number) {
  const rate = fps || (rtt > 40 ? 15 : rtt > 15 ? 30 : 60);
  return still >= 10 ? 150 : 1000 / rate;
}

// Require sustained headroom before increasing capture cost.
export function adapt(
  level: number,
  good: number,
  rtt: number,
  drops: number,
  frameMs: number,
  still: number,
) {
  if (still >= 10) return { level, good: 0 };
  if (rtt > 70 || drops >= 4 || frameMs > 95)
    return { level: Math.max(0, level - 1), good: 0 };
  if (rtt < 25 && !drops && frameMs < 35) {
    if (good >= 4) return { level: Math.min(2, level + 1), good: 0 };
    return { level, good: good + 1 };
  }
  return { level, good: 0 };
}

export function pixel(p: number, n: number) {
  return Math.min(n - 1, Math.max(0, Math.floor(p * n)));
}
export function wheelSteps(rest: number, delta: number, mode: number) {
  const value = rest + delta * (mode === 1 ? 1 : mode === 2 ? 20 : 0.03);
  const steps = Math.trunc(value);
  return { steps, rest: value - steps };
}

export function inputQueue(report: (e: unknown) => void) {
  const queue: { op: string; run: () => Promise<void> }[] = [];
  let active = false;
  return async (op: string, run: () => Promise<void>) => {
    if (op === "release") queue.length = 0;
    if (op === "mouse_move" && queue.at(-1)?.op === op) queue.pop();
    queue.push({ op, run });
    if (active) return;
    active = true;
    while (queue.length) {
      try {
        await queue.shift()!.run();
      } catch (e) {
        report(e);
      }
    }
    active = false;
  };
}

export function adaptivePolicy() {
  let level = 1,
    good = 0,
    cool = 0,
    avg = 0,
    throughput = 0;
  return (
    rtt: number,
    drops: number,
    ms: number,
    still: number,
    render: number,
    bytes: number,
    elapsed: number,
  ) => {
    const sample = (bytes * 0.008) / elapsed;
    if (still >= 10) return { level, throughput };
    throughput = throughput ? 0.7 * throughput + 0.3 * sample : sample;
    avg = avg ? 0.6 * avg + 0.4 * ms : ms;
    if (cool > 0) {
      cool--;
      return { level, throughput };
    }
    const pressure = render > 45 || (sample < throughput * 0.5 && avg > 60);
    const next = adapt(level, good, rtt, pressure ? 4 : drops, avg, still);
    if (next.level !== level) cool = 2;
    level = next.level;
    good = next.good;
    return { level, throughput };
  };
}

export function outside(r: DOMRect, x: number, y: number) {
  return x < r.left || x >= r.right || y < r.top || y >= r.bottom;
}

// Keep ordinary window drags on the input channel while resolving a file hit.
export function dragAction(
  button: string | undefined,
  beyond: boolean,
  probing: boolean,
  file: boolean,
) {
  if (button !== "left" || !beyond) return "input";
  if (file) return "export";
  return probing ? "wait" : "input";
}
