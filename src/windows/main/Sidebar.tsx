import { useState } from "react";
import { ClipboardList, History, Image, Settings, Star, Type } from "lucide-react";
import type { Category, SourceCount } from "../../lib/types";
import { friendlySource } from "../../lib/format";

export const CATEGORIES = [
  { key: "all", label: "全部记录", icon: History },
  { key: "text", label: "文本", icon: Type },
  { key: "image", label: "图片", icon: Image },
  { key: "pinned", label: "收藏", icon: Star },
] as const;
const COLLAPSED_SOURCE_COUNT = 10;

export function Sidebar({
  category,
  source,
  sources,
  onChangeCategory,
  onChangeSource,
  onSettings,
}: {
  category: Category;
  source: string | null;
  sources: SourceCount[];
  onChangeCategory: (category: Category) => void;
  onChangeSource: (source: string) => void;
  onSettings: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const hiddenCount = Math.max(0, sources.length - COLLAPSED_SOURCE_COUNT);
  const visibleSources = expanded
    ? sources
    : sources.slice(0, COLLAPSED_SOURCE_COUNT);

  return (
    <aside className="flex w-44 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--bg)] px-3 pb-3 sm:w-48">
      <div className="flex h-[68px] shrink-0 items-center gap-2.5 px-2 text-lg font-bold tracking-tight">
        <span className="brand-mark"><ClipboardList size={20} strokeWidth={2.1} /></span>
        ClipBox
      </div>
      <nav aria-label="历史分类">
        {CATEGORIES.map(({ key, label, icon: Icon }) => (
          <button key={key} className="nav-item" aria-current={category === key && !source}
            onClick={() => onChangeCategory(key)}>
            <Icon size={16} />{label}
          </button>
        ))}
      </nav>
      <div className="mx-2 mt-4 border-t border-[var(--border)] pt-4 pb-2 text-xs font-medium text-[var(--muted)]">
        来源应用
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {visibleSources.map((entry) => (
          <button
            key={entry.source}
            title={entry.source}
            onClick={() => onChangeSource(entry.source)}
            aria-current={source === entry.source}
            className="nav-item source-item"
          >
            <span className="source-letter">{friendlySource(entry.source).slice(0, 1)}</span>
            <span className="truncate">{friendlySource(entry.source)}</span>
            <span className="ml-auto text-xs tabular-nums text-[var(--muted)]">{entry.count}</span>
          </button>
        ))}
        {!sources.length && <p className="px-2 text-xs text-[var(--muted)]">暂无来源</p>}
        {hiddenCount > 0 && (
          <button
            onClick={() => setExpanded((value) => !value)}
            className="block w-full rounded-lg px-3 py-1.5 text-left text-xs text-[var(--muted)] hover:bg-[var(--hover)] hover:text-[var(--text)]"
          >
            {expanded ? "收起" : `展开更多（${hiddenCount}）`}
          </button>
        )}
      </div>
      <div className="mt-2 border-t border-[var(--border)] pt-2">
        <button onClick={onSettings} title="设置（Ctrl+,）" className="nav-item">
          <Settings size={16} />设置 <kbd className="ml-auto">Ctrl+,</kbd>
        </button>
      </div>
    </aside>
  );
}
