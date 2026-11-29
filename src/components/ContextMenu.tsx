import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { clampMenuPosition } from "../lib/menu";

export interface MenuAction {
  label: string;
  danger?: boolean;
  onClick: () => void;
}

export function ContextMenu({
  x,
  y,
  actions,
  onClose,
}: {
  x: number;
  y: number;
  actions: MenuAction[];
  onClose: () => void;
}) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState({ left: x, top: y });

  useLayoutEffect(() => {
    const node = menuRef.current;
    if (!node) return;
    setPosition(
      clampMenuPosition(
        x,
        y,
        node.offsetWidth,
        node.offsetHeight,
        window.innerWidth,
        window.innerHeight,
      ),
    );
  }, [x, y]);

  useEffect(() => {
    const close = (event: MouseEvent) => {
      if (
        menuRef.current &&
        event.target instanceof Node &&
        menuRef.current.contains(event.target)
      ) {
        return;
      }
      onClose();
    };
    // Use mousedown so right-clicking another row closes this menu before the
    // new menu opens; a bubbling "contextmenu" listener would close the new one.
    window.addEventListener("mousedown", close);
    window.addEventListener("click", close);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("click", close);
    };
  }, [onClose]);

  return (
    <div
      ref={menuRef}
      role="menu"
      className="fixed z-50 min-w-36 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel)] py-1 text-sm shadow-xl"
      style={{ left: position.left, top: position.top }}
      onClick={(event) => event.stopPropagation()}
      onMouseDown={(event) => event.stopPropagation()}
    >
      {actions.map((action) => (
        <button
          key={action.label}
          type="button"
          role="menuitem"
          onClick={() => {
            action.onClick();
            onClose();
          }}
          className={`block w-full px-3 py-1.5 text-left hover:bg-[var(--hover)] ${
            action.danger ? "text-red-500" : ""
          }`}
        >
          {action.label}
        </button>
      ))}
    </div>
  );
}
