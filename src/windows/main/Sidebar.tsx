import type { Category, SourceCount } from "../../lib/types";
import { friendlySource } from "../../lib/format";
const CATEGORIES: { key: Category; label: string }[] = [
  { key: "all", label: "全部" }, { key: "text", label: "文本" }, { key: "image", label: "图片" }, { key: "pinned", label: "收藏" },
];
export function Sidebar({ category, source, sources, onChangeCategory, onChangeSource }: {
  category: Category; source: string | null; sources: SourceCount[];
  onChangeCategory: (category: Category) => void; onChangeSource: (source: string) => void;
}) {
  return (
    <aside className="flex w-44 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--panel)] p-2">
      {CATEGORIES.map((entry) => {
        const active = category === entry.key && source === null;
        return (
          <button key={entry.key} onClick={() => onChangeCategory(entry.key)}
            className={`mb-1 block w-full rounded-lg px-3 py-2 text-left text-sm ${active ? "bg-[var(--accent-soft)] font-medium text-[var(--accent)]" : "hover:bg-[var(--hover)]"}`}>{entry.label}</button>
        );
      })}
      <div className="mt-4 px-3 text-[11px] font-medium uppercase tracking-wide text-[var(--muted)]">来源</div>
      <div className="mt-1 min-h-0 flex-1 overflow-y-auto">
        {sources.slice(0, 10).map((entry) => (
          <button key={entry.source} onClick={() => onChangeSource(entry.source)}
            className={`block w-full truncate rounded-lg px-3 py-1.5 text-left text-sm ${source === entry.source ? "bg-[var(--accent-soft)] text-[var(--accent)]" : "text-[var(--muted)] hover:bg-[var(--hover)]"}`}>
            {friendlySource(entry.source)}<span className="ml-1 text-[10px] opacity-70">{entry.count}</span>
          </button>
        ))}
      </div>
    </aside>
  );
}
