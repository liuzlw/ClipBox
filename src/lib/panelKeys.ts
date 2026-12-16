/**
 * Whether a Delete/Backspace press should remove the selected history item
 * instead of editing the search box. While typing, only Delete on an empty
 * query targets the list; Backspace always belongs to the text input.
 */
export function isPanelDeleteKey(
  key: string,
  typing: boolean,
  hasQuery: boolean,
): boolean {
  if (key === "Delete") return !typing || !hasQuery;
  if (key === "Backspace") return !typing;
  return false;
}
