export function moveIndex(current: number, count: number, delta: number): number {
  if (count <= 0) return 0;
  return ((current + delta) % count + count) % count;
}

export function clampIndex(current: number, count: number): number {
  if (count <= 0) return 0;
  return Math.min(Math.max(current, 0), count - 1);
}
