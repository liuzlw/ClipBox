export function clampMenuPosition(
  x: number,
  y: number,
  width: number,
  height: number,
  viewportWidth: number,
  viewportHeight: number,
  padding = 4,
) {
  const left = Math.min(
    Math.max(padding, x),
    Math.max(padding, viewportWidth - width - padding),
  );
  const top =
    y + height + padding > viewportHeight
      ? Math.max(padding, y - height - padding)
      : Math.min(y, Math.max(padding, viewportHeight - height - padding));
  return { left, top };
}
