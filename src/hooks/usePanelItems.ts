import { useMemo } from "react";
import { useItems } from "./useItems";

export function usePanelItems(query: string) {
  const favorites = useItems({ query, pinnedOnly: true, pageSize: 10 });
  const recent = useItems({ query, excludePinned: true, pageSize: 100 });
  const error = favorites.error ?? recent.error;
  // Both pages must belong to the current input before any action is enabled.
  const pending = favorites.appliedQuery !== query || recent.appliedQuery !== query;
  const busy = pending || favorites.loading || recent.loading;
  const rows = useMemo(() => {
    // A pin change can arrive between the two IPC responses.
    const ids = new Set(favorites.items.map((item) => item.id));
    return recent.items.filter((item) => !ids.has(item.id));
  }, [favorites.items, recent.items]);
  const visible = useMemo(
    () => pending || error ? [] : [...favorites.items, ...rows],
    [pending, error, favorites.items, rows],
  );
  return { favorites, recent, rows, visible, busy, error };
}
