import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Copy, X } from "lucide-react";
import { api } from "../../lib/ipc";
import type { ItemDetail, ItemPreview } from "../../lib/types";
import { formatBytes, friendlySource, kindLabel, relativeTime } from "../../lib/format";

export function DetailOverlay({
  item,
  onClose,
  onToast,
}: {
  item: ItemPreview;
  onClose: () => void;
  onToast: (message: string) => void;
}) {
  const [detail, setDetail] = useState<ItemDetail | null>(null);

  useEffect(() => {
    api
      .getItem(item.id)
      .then(setDetail)
      .catch((error) => onToast(String(error)));
  }, [item.id, onToast]);

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/40 p-8"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="条目详情"
    >
      <div
        className="flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl bg-[var(--panel)] shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
          <div className="min-w-0 text-sm">
            <span className="font-medium">{kindLabel(item.kind)}</span>
            <span className="ml-2 text-[var(--muted)]">
              {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
            </span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-[var(--muted)] hover:bg-[var(--hover)]"
            aria-label="关闭"
          >
            <X size={18} />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-4">
          {!detail ? (
            <p className="text-sm text-[var(--muted)]">加载中…</p>
          ) : detail.kind === "text" ? (
            <pre className="whitespace-pre-wrap break-words font-sans text-sm">
              {detail.content}
            </pre>
          ) : detail.imagePath ? (
            <img
              src={convertFileSrc(detail.imagePath)}
              alt=""
              className="mx-auto max-h-[60vh] rounded object-contain"
            />
          ) : (
            <p className="text-sm text-red-500">图片文件已丢失</p>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-3 text-xs text-[var(--muted)]">
          <span>
            {detail?.width && detail.height ? `${detail.width}×${detail.height}` : ""}
            {detail?.sizeBytes ? ` · ${formatBytes(detail.sizeBytes)}` : ""}
          </span>
          <button
            type="button"
            onClick={() => {
              void api
                .copyItem(item.id)
                .then(() => onToast("已复制到剪贴板"))
                .catch((error) => onToast(String(error)));
            }}
            className="flex items-center gap-1 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-white hover:opacity-90"
          >
            <Copy size={14} />
            复制
          </button>
        </div>
      </div>
    </div>
  );
}
