import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { ItemPreview } from "../lib/types";
import { useDebouncedValue } from "./useDebouncedValue";

interface UseItemsParams {
  query?: string;
  kind?: "all" | "text" | "image";
  source?: string | null;
  pinnedOnly?: boolean;
  pageSize?: number;
}

export function useItems({
  query = "",
  kind = "all",
  source = null,
  pinnedOnly = false,
  pageSize = 100,
}: UseItemsParams = {}) {
  const debouncedQuery = useDebouncedValue(query, 150);
  const [items, setItems] = useState<ItemPreview[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadPage = useCallback(
    async (offset: number, append: boolean) => {
      setLoading(true);
      try {
        const page = await api.listItems({
          query: debouncedQuery.trim() ? debouncedQuery : undefined,
          kind: kind === "all" ? undefined : kind,
          source: source ?? undefined,
          pinnedOnly,
          offset,
          limit: pageSize,
        });
        setItems((previous) => (append ? [...previous, ...page.items] : page.items));
        setTotal(page.total);
        setError(null);
      } catch (reason) {
        setError(String(reason));
      } finally {
        setLoading(false);
      }
    },
    [debouncedQuery, kind, source, pinnedOnly, pageSize],
  );

  useEffect(() => {
    void loadPage(0, false);
  }, [loadPage]);

  useEffect(() => {
    const unlisten = listen("items://changed", () => {
      void loadPage(0, false);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, [loadPage]);

  const loadMore = useCallback(() => {
    void loadPage(items.length, true);
  }, [items.length, loadPage]);

  const reload = useCallback(() => loadPage(0, false), [loadPage]);

  return { items, total, loading, error, loadMore, reload };
}
