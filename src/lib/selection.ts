export function toggleOrdered(
  order: number[],
  id: number,
  checked: boolean,
): number[] {
  const rest = order.filter((entry) => entry !== id);
  return checked ? [...rest, id] : rest;
}
