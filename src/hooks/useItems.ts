import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { ItemPreview } from "../lib/types";
import { useDebouncedValue } from "./useDebouncedValue";

export interface UseItemsParams {
  query?: string;
  kind?: "all" | "text" | "image";
  source?: string | null;
  pinnedOnly?: boolean;
  excludePinned?: boolean;
  pageSize?: number;
}

export function useItems({
  query = "",
  kind = "all",
  source = null,
  pinnedOnly = false,
  excludePinned = false,
  pageSize = 100,
}: UseItemsParams = {}) {
  const debouncedQuery = useDebouncedValue(query, 150);
  const [items, setItems] = useState<ItemPreview[]>([]);
  const [appliedQuery, setAppliedQuery] = useState("");
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const generation = useRef(0);
  const pending = useRef(0);

  const loadPage = useCallback(
    async (offset: number, append: boolean) => {
      const id = ++generation.current;
      pending.current += 1;
      setLoading(true);
      try {
        const page = await api.listItems({
          query: debouncedQuery.trim() ? debouncedQuery : undefined,
          kind: kind === "all" ? undefined : kind,
          source: source ?? undefined,
          pinnedOnly,
          excludePinned,
          offset,
          limit: pageSize,
        });
        if (id !== generation.current) return;
        setItems((previous) => {
          if (!append) return page.items;
          const seen = new Set(previous.map((item) => item.id));
          const fresh = page.items.filter((item) => !seen.has(item.id));
          return [...previous, ...fresh];
        });
        setAppliedQuery(debouncedQuery);
        setTotal(page.total);
        setError(null);
      } catch (reason) {
        if (id !== generation.current) return;
        setError(String(reason));
      } finally {
        pending.current -= 1;
        setLoading(pending.current > 0);
      }
    },
    [debouncedQuery, kind, source, pinnedOnly, excludePinned, pageSize],
  );

  useEffect(() => {
    void loadPage(0, false);
  }, [loadPage]);

  useEffect(() => {
    const unlisten = listen("items://changed", () => {
      void loadPage(0, false);
    }).catch(() => null);
    return () => {
      void unlisten.then((off) => off?.());
    };
  }, [loadPage]);

  const loadMore = useCallback(() => {
    if (pending.current > 0) return;
    void loadPage(items.length, true);
  }, [items.length, loadPage]);

  const reload = useCallback(() => loadPage(0, false), [loadPage]);

  return { items, total, loading, error, loadMore, reload, appliedQuery };
}
