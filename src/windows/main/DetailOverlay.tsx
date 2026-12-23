import { useEffect, useRef, useState } from "react";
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
  const [detail, setDetail] = useState<ItemDetail | null | undefined>(undefined);
  const [imageFailed, setImageFailed] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const dialogRef = useRef<HTMLDivElement>(null);
  const closeRef = useRef<HTMLButtonElement>(null);
  const onCloseRef = useRef(onClose);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    setDetail(undefined);
    setImageFailed(false);
    setLoadError(null);
    let active = true;
    api
      .getItem(item.id)
      .then((next) => {
        if (active) setDetail(next);
      })
      .catch((error) => {
        if (active) setLoadError(String(error));
      });
    return () => {
      active = false;
    };
  }, [item.id, reloadToken]);

  useEffect(() => {
    const previous =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeRef.current?.focus();

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onCloseRef.current();
        return;
      }
      if (event.key !== "Tab") return;
      const focusables = dialogRef.current?.querySelectorAll<HTMLElement>(
        'button:not([disabled]), [href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
      );
      if (!focusables || focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement;
      const inside = dialogRef.current?.contains(active) ?? false;
      if (event.shiftKey && (!inside || active === first)) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && active === last) {
        event.preventDefault();
        first.focus();
      }
    };

    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      previous?.focus();
    };
  }, []);

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/40 p-8"
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
      role="dialog"
      aria-modal="true"
      aria-label="条目详情"
    >
      <div
        ref={dialogRef}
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
            ref={closeRef}
            type="button"
            onClick={onClose}
            className="rounded p-1 text-[var(--muted)] hover:bg-[var(--hover)]"
            aria-label="关闭"
          >
            <X size={18} />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-4">
          {loadError ? (
            <div className="flex flex-col items-start gap-2">
              <p className="text-sm text-red-500">加载失败：{loadError}</p>
              <button
                type="button"
                onClick={() => setReloadToken((value) => value + 1)}
                className="rounded-lg border border-[var(--border)] px-3 py-1 text-sm hover:bg-[var(--hover)]"
              >
                重试
              </button>
            </div>
          ) : detail === undefined ? (
            <p className="text-sm text-[var(--muted)]">加载中…</p>
          ) : detail === null ? (
            <p className="text-sm text-[var(--muted)]">条目已删除或已被清理</p>
          ) : detail.kind === "text" ? (
            <pre className="whitespace-pre-wrap break-words font-sans text-sm">
              {detail.content}
            </pre>
          ) : detail.imagePath && !imageFailed ? (
            <img
              src={convertFileSrc(detail.imagePath)}
              alt="剪贴板图片"
              onError={() => setImageFailed(true)}
              className="mx-auto max-h-[60vh] max-w-full rounded object-contain"
            />
          ) : (
            <p className="text-sm text-red-500">图片文件已丢失</p>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-3 text-xs text-[var(--muted)]">
          <span>
            {[
              detail?.width && detail.height ? `${detail.width}×${detail.height}` : null,
              detail?.sizeBytes ? formatBytes(detail.sizeBytes) : null,
            ].filter(Boolean).join(" · ")}
          </span>
          <button
            type="button"
            disabled={!detail}
            onClick={() => {
              void api
                .copyItem(item.id)
                .then(() => onToast("已复制到剪贴板"))
                .catch((error) => onToast(String(error)));
            }}
            className="flex items-center gap-1 rounded-lg bg-[var(--primary)] px-3 py-1.5 text-white hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Copy size={14} />
            复制
          </button>
        </div>
      </div>
    </div>
  );
}
