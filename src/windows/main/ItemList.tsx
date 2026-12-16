import { ImageIcon, Pin, Star } from "lucide-react";
import type { MouseEvent as ReactMouseEvent } from "react";
import type { ItemPreview } from "../../lib/types";
import { friendlySource, relativeTime } from "../../lib/format";
import { Thumb } from "../../components/Thumb";

export function ItemList({
  items,
  total,
  loading,
  hasFilter,
  selectedId,
  checkedIds,
  onSelect,
  onToggleCheck,
  onToggleTop,
  onOpen,
  onContextMenu,
  onLoadMore,
}: {
  items: ItemPreview[];
  total: number;
  loading: boolean;
  hasFilter: boolean;
  selectedId: number | null;
  checkedIds: number[];
  onSelect: (id: number) => void;
  onToggleCheck: (item: ItemPreview, checked: boolean) => void;
  onToggleTop: (item: ItemPreview) => void;
  onOpen: (item: ItemPreview) => void;
  onContextMenu: (event: ReactMouseEvent, item: ItemPreview) => void;
  onLoadMore: () => void;
}) {
  if (items.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-2 text-[var(--muted)]">
        <ImageIcon size={32} />
        {loading ? (
          <>
            <p className="text-sm">加载中…</p>
            <p className="text-xs">正在读取剪贴板历史</p>
          </>
        ) : hasFilter ? (
          <p className="text-sm">没有匹配的内容</p>
        ) : (
          <>
            <p className="text-sm">还没有剪贴板记录</p>
            <p className="text-xs">复制文字或图片后，它们会出现在这里</p>
          </>
        )}
      </div>
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-2">
      {items.map((item) => (
        <div key={item.id} className="mb-1 flex items-center gap-2 pl-2">
          <span
            className="flex h-4 w-4 shrink-0 items-center justify-center"
            title={item.kind !== "text" ? "批量复制仅支持文本" : undefined}
          >
            <input
              type="checkbox"
              className={`h-4 w-4 shrink-0 accent-[var(--accent)] ${
                item.kind !== "text" ? "pointer-events-none" : ""
              }`}
              checked={checkedIds.includes(item.id)}
              disabled={item.kind !== "text"}
              aria-label={
                item.kind !== "text"
                  ? `批量选择（仅支持文本）：${item.preview}`
                  : `批量选择：${item.preview}`
              }
              onClick={(event) => event.stopPropagation()}
              onChange={(event) => onToggleCheck(item, event.target.checked)}
            />
          </span>
          <button
            onClick={() => onSelect(item.id)}
            onDoubleClick={() => onOpen(item)}
            onContextMenu={(event) => onContextMenu(event, item)}
            className={`flex min-w-0 flex-1 items-center gap-3 rounded-lg px-3 py-2 text-left ${
              selectedId === item.id ? "bg-[var(--accent-soft)]" : "hover:bg-[var(--hover)]"
            }`}
          >
            <Thumb item={item} className="h-11 w-14 shrink-0" />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm">{item.preview}</span>
              <span className="block truncate text-[11px] text-[var(--muted)]">
                {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                {item.kind === "image" && item.width && item.height
                  ? ` · ${item.width}×${item.height}`
                  : ""}
              </span>
            </span>
            {item.pinned && (
              <Star size={14} className="shrink-0 fill-amber-400 text-amber-500" />
            )}
          </button>
          <button
            type="button"
            onClick={() => onToggleTop(item)}
            aria-pressed={item.topped}
            aria-label={item.topped ? "取消置顶" : "置顶"}
            title={item.topped ? "取消置顶" : "置顶"}
            className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg ${
              item.topped
                ? "text-[var(--accent)]"
                : "text-[var(--muted)] hover:bg-[var(--hover)] hover:text-[var(--text)]"
            }`}
          >
            <Pin size={14} className={item.topped ? "fill-current" : ""} />
          </button>
        </div>
      ))}

      {items.length < total && (
        <div className="flex justify-center py-3">
          <button
            onClick={onLoadMore}
            disabled={loading}
            className="rounded-lg border border-[var(--border)] px-4 py-1.5 text-xs text-[var(--muted)] hover:bg-[var(--hover)] disabled:opacity-50"
          >
            {loading ? "加载中…" : `加载更多（${items.length}/${total}）`}
          </button>
        </div>
      )}
    </div>
  );
}
