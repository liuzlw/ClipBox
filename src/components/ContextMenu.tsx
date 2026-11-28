import { useEffect } from "react";
export interface MenuAction { label: string; danger?: boolean; onClick: () => void; }
export function ContextMenu({ x, y, actions, onClose }: { x: number; y: number; actions: MenuAction[]; onClose: () => void; }) {
  useEffect(() => {
    const close = () => onClose();
    window.addEventListener("click", close);
    window.addEventListener("contextmenu", close);
    return () => { window.removeEventListener("click", close); window.removeEventListener("contextmenu", close); };
  }, [onClose]);
  return (
    <div className="fixed z-50 min-w-36 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel)] py-1 text-sm shadow-xl"
      style={{ left: x, top: y }} onClick={(event) => event.stopPropagation()}>
      {actions.map((action) => (
        <button key={action.label} onClick={() => { action.onClick(); onClose(); }}
          className={`block w-full px-3 py-1.5 text-left hover:bg-[var(--hover)] ${action.danger ? "text-red-500" : ""}`}>{action.label}</button>
      ))}
    </div>
  );
}
