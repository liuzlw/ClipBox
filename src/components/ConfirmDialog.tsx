export function ConfirmDialog({ open, title, body, confirmText = "确认", danger = false, onConfirm, onCancel }: {
  open: boolean; title: string; body: string; confirmText?: string; danger?: boolean;
  onConfirm: () => void; onCancel: () => void;
}) {
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-6" onClick={onCancel}>
      <div className="w-full max-w-sm rounded-xl bg-[var(--panel)] p-5 shadow-2xl" onClick={(e) => e.stopPropagation()}>
        <h3 className="text-base font-semibold">{title}</h3>
        <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{body}</p>
        <div className="mt-5 flex justify-end gap-2 text-sm">
          <button onClick={onCancel} className="rounded-lg border border-[var(--border)] px-4 py-1.5 hover:bg-[var(--hover)]">取消</button>
          <button onClick={onConfirm} className={`rounded-lg px-4 py-1.5 text-white ${danger ? "bg-red-500 hover:bg-red-600" : "bg-[var(--accent)] hover:opacity-90"}`}>{confirmText}</button>
        </div>
      </div>
    </div>
  );
}
