export type Retry = { epoch: number; attempt: number; at: number };
const delays = [1000, 2000, 4000, 8000];
export function retryAfter(
  epoch: number,
  attempt = 0,
  error?: unknown,
): Retry | undefined {
  if (attempt >= delays.length || attempt < 0) return;
  if (attempt > 0 && !/timed out|deadline|timeout/i.test(String(error))) return;
  return { epoch, attempt, at: Date.now() + delays[attempt] };
}
