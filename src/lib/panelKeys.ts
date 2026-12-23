/** Backspace never deletes history, including when forwarded to window. */
export function isPanelDeleteKey(
  key: string,
  typing: boolean,
  hasQuery: boolean,
): boolean {
  return key === "Delete" && (!typing || !hasQuery);
}
