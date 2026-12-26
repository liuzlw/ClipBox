import { useCallback, useEffect, useId, useRef, useState } from "react";
import type { ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, Database, FolderOpen, History, ShieldCheck, SlidersHorizontal, Trash2, type LucideIcon } from "lucide-react";
import { api } from "../../lib/ipc";
import { formatBytes } from "../../lib/format";
import { applyTheme } from "../../lib/theme";
import type { Settings, SettingsView, Stats } from "../../lib/types";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Toast } from "../../components/Toast";

export function SettingsPage({
  onBack,
  onToast,
  lastPlacement,
}: {
  onBack: () => void;
  onToast: (message: string) => void;
  lastPlacement: string | null;
}) {
  const [view, setView] = useState<SettingsView | null>(null);
  const [blacklistText, setBlacklistText] = useState("");
  const [stats, setStats] = useState<Stats | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [conflict, setConflict] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const hotkeyId = useId();
  const hotkeyHintId = useId();
  const positionId = useId();
  const positionHintId = useId();
  const autoPasteId = useId();
  const autoPasteHintId = useId();
  const autostartId = useId();
  const autostartHintId = useId();
  const themeId = useId();
  const maxItemsId = useId();
  const maxItemsHintId = useId();
  const maxDaysId = useId();
  const maxDaysHintId = useId();
  const maxImageMbId = useId();
  const maxImageMbHintId = useId();
  const blacklistId = useId();
  const blacklistHintId = useId();
  const toastTimer = useRef<number | null>(null);

  const notify = useCallback(
    (message: string) => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
      setToast(message);
      onToast(message);
      toastTimer.current = window.setTimeout(() => {
        setToast(null);
        toastTimer.current = null;
      }, 2000);
    },
    [onToast],
  );

  useEffect(() => {
    return () => {
      if (toastTimer.current !== null) window.clearTimeout(toastTimer.current);
    };
  }, []);

  const refreshStats = useCallback(() => {
    api
      .getStats()
      .then(setStats)
      .catch((error) => console.error("加载统计失败", error));
  }, []);

  const load = useCallback(async () => {
    setLoadError(null);
    try {
      const current = await api.getSettings();
      setView(current);
      setBlacklistText(current.blacklist.join("\n"));
      setConflict(current.hotkeyConflict);
      refreshStats();
    } catch (error) {
      setLoadError(String(error));
    }
  }, [refreshStats]);

  useEffect(() => {
    void load();
    const unConflict = listen<{ accelerator: string }>("hotkey://conflict", (event) => {
      setConflict(event.payload.accelerator);
      notify(`热键 ${event.payload.accelerator} 被其他程序占用`);
    }).catch(() => null);
    const unItems = listen("items://changed", refreshStats).catch(() => null);
    const unStorage = listen<{ message: string }>("storage://error", (event) =>
      notify(event.payload.message),
    ).catch(() => null);
    return () => {
      void unConflict.then((off) => off?.());
      void unItems.then((off) => off?.());
      void unStorage.then((off) => off?.());
    };
  }, [load, notify, refreshStats]);

  const patch = (values: Partial<SettingsView>) =>
    setView((current) => (current ? { ...current, ...values } : current));

  const save = async () => {
    if (!view) return;
    setSaving(true);
    try {
      const payload: Partial<Settings> = {
        hotkey: view.hotkey,
        panelPosition: view.panelPosition,
        autoPaste: view.autoPaste,
        maxItems: view.maxItems,
        maxDays: view.maxDays,
        maxImageMb: view.maxImageMb,
        autostart: view.autostart,
        theme: view.theme,
        blacklist: blacklistText.split(/\r?\n/),
      };
      const saved = await api.updateSettings(payload);
      setView(saved);
      setBlacklistText(saved.blacklist.join("\n"));
      setConflict(saved.hotkeyConflict);
      applyTheme(saved.theme);
      if (payload.autostart !== undefined && saved.autostart !== payload.autostart) {
        notify("开机自启设置失败，已恢复原设置");
      } else if (saved.hotkeyConflict) {
        notify(`设置已保存，但热键 ${saved.hotkeyConflict} 仍不可用`);
      } else {
        notify("设置已保存");
      }
    } catch (error) {
      notify(String(error));
      try {
        const disk = await api.getSettings();
        setView(disk);
        setBlacklistText(disk.blacklist.join("\n"));
        setConflict((current) => disk.hotkeyConflict ?? current);
      } catch (reloadError) {
        console.error("重新加载设置失败", reloadError);
      }
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="relative flex h-full flex-col bg-[var(--bg)] text-[var(--text)]">
      <header className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-3">
        <button
          onClick={onBack}
          className="flex items-center gap-1 rounded-lg px-2 py-1 text-sm text-[var(--muted)] hover:bg-[var(--hover)]"
        >
          <ArrowLeft size={16} />
          返回
        </button>
        <span className="text-lg font-semibold">设置</span>
        <button
          onClick={() => void save()}
          disabled={saving || !view}
          className="ml-auto rounded-lg bg-[var(--primary)] px-4 py-1.5 text-sm text-white hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {saving ? "保存中…" : "保存"}
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto p-5">
        <div className="mx-auto max-w-2xl space-y-5">
          {view === null ? (
            loadError ? (
              <div className="flex flex-col items-start gap-3 rounded-xl border border-[var(--border)] bg-[var(--panel)] p-4">
                <p className="text-sm text-red-500">{loadError}</p>
                <button
                  onClick={() => void load()}
                  className="rounded-lg border border-[var(--border)] px-3 py-1.5 text-sm hover:bg-[var(--hover)]"
                >
                  重试
                </button>
              </div>
            ) : (
              <p className="text-sm text-[var(--muted)]">加载中…</p>
            )
          ) : (
            <>
              {conflict && (
                <div
                  role="alert"
                  className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-600"
                >
                  热键 {conflict} 被其他程序占用，请更换后保存。
                </div>
              )}

              <Section icon={SlidersHorizontal} title="通用">
                <Row
                  label="全局热键"
                  hint="例如 Ctrl+Shift+V，冲突时请更换"
                  htmlFor={hotkeyId}
                  describedBy={hotkeyHintId}
                >
                  <input
                    id={hotkeyId}
                    aria-describedby={hotkeyHintId}
                    value={view.hotkey}
                    onChange={(event) => patch({ hotkey: event.target.value })}
                    className="w-44 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none focus:border-[var(--accent)]"
                  />
                </Row>
                <Row
                  label="面板弹出位置"
                  hint="智能模式优先跟随文字光标，无法定位时在鼠标所在屏幕居中"
                  htmlFor={positionId}
                  describedBy={positionHintId}
                >
                  <select
                    id={positionId}
                    value={view.panelPosition}
                    aria-describedby={positionHintId}
                    onChange={(event) =>
                      patch({ panelPosition: event.target.value as Settings["panelPosition"] })
                    }
                    className="w-44 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm"
                  >
                    <option value="smart">智能跟随光标</option>
                    <option value="mouse">跟随鼠标</option>
                    <option value="center">屏幕居中</option>
                  </select>
                </Row>
                {lastPlacement && (
                  <p className="rounded-lg bg-[var(--bg)] px-3 py-2 text-xs text-[var(--muted)]">
                    上次定位 · {lastPlacement}
                  </p>
                )}
                <Row
                  label="选中后自动粘贴"
                  hint="关闭后仅复制到剪贴板"
                  htmlFor={autoPasteId}
                  describedBy={autoPasteHintId}
                >
                  <Toggle
                    id={autoPasteId}
                    label="选中后自动粘贴"
                    describedBy={autoPasteHintId}
                    checked={view.autoPaste}
                    onChange={(autoPaste) => patch({ autoPaste })}
                  />
                </Row>
                <Row
                  label="开机自启"
                  hint="静默启动到托盘"
                  htmlFor={autostartId}
                  describedBy={autostartHintId}
                >
                  <Toggle
                    id={autostartId}
                    label="开机自启"
                    describedBy={autostartHintId}
                    checked={view.autostart}
                    onChange={(autostart) => patch({ autostart })}
                  />
                </Row>
                <Row label="主题" htmlFor={themeId}>
                  <select
                    id={themeId}
                    value={view.theme}
                    onChange={(event) =>
                      patch({ theme: event.target.value as Settings["theme"] })
                    }
                    className="rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none"
                  >
                    <option value="system">跟随系统</option>
                    <option value="light">浅色</option>
                    <option value="dark">深色</option>
                  </select>
                </Row>
              </Section>

              <Section icon={History} title="保留策略">
                <Row
                  label="最多保留条数"
                  hint="100–5000，收藏项不受限制"
                  htmlFor={maxItemsId}
                  describedBy={maxItemsHintId}
                >
                  <NumberInput
                    id={maxItemsId}
                    describedBy={maxItemsHintId}
                    value={view.maxItems}
                    min={100}
                    max={5000}
                    onChange={(maxItems) => patch({ maxItems })}
                  />
                </Row>
                <Row
                  label="最多保留天数"
                  hint="0 表示不限"
                  htmlFor={maxDaysId}
                  describedBy={maxDaysHintId}
                >
                  <NumberInput
                    id={maxDaysId}
                    describedBy={maxDaysHintId}
                    value={view.maxDays}
                    min={0}
                    max={365}
                    onChange={(maxDays) => patch({ maxDays })}
                  />
                </Row>
                <Row
                  label="单张图片上限"
                  hint="MB，超出不记录"
                  htmlFor={maxImageMbId}
                  describedBy={maxImageMbHintId}
                >
                  <NumberInput
                    id={maxImageMbId}
                    describedBy={maxImageMbHintId}
                    value={view.maxImageMb}
                    min={1}
                    max={100}
                    onChange={(maxImageMb) => patch({ maxImageMb })}
                  />
                </Row>
              </Section>

              <Section icon={ShieldCheck} title="敏感内容">
                <Row
                  label="不记录以下应用"
                  hint="每行一个进程名，大小写不敏感"
                  htmlFor={blacklistId}
                  describedBy={blacklistHintId}
                >
                  <textarea
                    id={blacklistId}
                    aria-describedby={blacklistHintId}
                    value={blacklistText}
                    onChange={(event) => setBlacklistText(event.target.value)}
                    rows={5}
                    className="w-full rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
                  />
                </Row>
              </Section>

              <Section icon={Database} title="存储">
                <div className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-5">
                  <Stat label="总条目" value={stats ? String(stats.total) : "—"} />
                  <Stat label="文本" value={stats ? String(stats.textCount) : "—"} />
                  <Stat label="图片" value={stats ? String(stats.imageCount) : "—"} />
                  <Stat
                    label="收藏"
                    value={stats ? String(stats.pinnedCount) : "—"}
                  />
                  <Stat
                    label="占用空间"
                    value={stats ? formatBytes(stats.diskBytes) : "—"}
                  />
                </div>
                <div className="mt-3 flex flex-wrap gap-2">
                  <button
                    onClick={() => {
                      void api.openLogsDir().catch((error) => notify(String(error)));
                    }}
                    className="flex items-center gap-1 rounded-lg border border-[var(--border)] px-3 py-1.5 text-sm hover:bg-[var(--hover)]"
                  >
                    <FolderOpen size={14} />
                    打开日志目录
                  </button>
                  <button
                    onClick={() => setConfirmClear(true)}
                    className="flex items-center gap-1 rounded-lg border border-red-200 px-3 py-1.5 text-sm text-red-500 hover:bg-red-50"
                  >
                    <Trash2 size={14} />
                    清除全部数据
                  </button>
                </div>
              </Section>
            </>
          )}
        </div>
      </div>

      <ConfirmDialog
        open={confirmClear}
        title="清除全部数据？"
        body="将删除所有历史记录、图片和设置，并立即重启应用。此操作不可撤销。"
        confirmText="清除并重启"
        danger
        onCancel={() => setConfirmClear(false)}
        onConfirm={() => {
          setConfirmClear(false);
          notify("正在清除…");
          void api.clearAllData().catch((error) => notify(String(error)));
        }}
      />

      <Toast message={toast} />
    </div>
  );
}

function Section({ title, icon: Icon, children }: { title: string; icon: LucideIcon; children: ReactNode }) {
  return (
    <section className="rounded-xl border border-[var(--border)] bg-[var(--panel)] p-4">
      <h2 className="mb-4 flex items-center gap-2 border-b border-[var(--border)] pb-3 text-[15px] font-semibold"><Icon size={17} className="text-[var(--accent)]" />{title}</h2>
      <div className="space-y-4">{children}</div>
    </section>
  );
}

function Row({
  label,
  hint,
  htmlFor,
  describedBy,
  children,
}: {
  label: string;
  hint?: string;
  htmlFor?: string;
  describedBy?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-4">
      <div className="min-w-0">
        <label htmlFor={htmlFor} className="text-sm">
          {label}
        </label>
        {hint && (
          <div id={describedBy} className="mt-0.5 text-xs text-[var(--muted)]">
            {hint}
          </div>
        )}
      </div>
      <div className="shrink-0 has-[textarea]:w-1/2">{children}</div>
    </div>
  );
}

function Toggle({
  checked,
  onChange,
  label,
  id,
  describedBy,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  id?: string;
  describedBy?: string;
}) {
  return (
    <button
      id={id}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 rounded-full transition ${
        checked ? "bg-[var(--primary)]" : "bg-[var(--border)]"
      }`}
      role="switch"
      aria-checked={checked}
      aria-label={label}
      aria-describedby={describedBy}
    >
      <span
        className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition ${
          checked ? "left-[22px]" : "left-0.5"
        }`}
      />
    </button>
  );
}

function NumberInput({
  value,
  min,
  max,
  onChange,
  id,
  describedBy,
}: {
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
  id?: string;
  describedBy?: string;
}) {
  return (
    <input
      id={id}
      aria-describedby={describedBy}
      type="number"
      value={value}
      min={min}
      max={max}
      onChange={(event) => onChange(Number(event.target.value))}
      className="w-24 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none focus:border-[var(--accent)]"
    />
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg bg-[var(--hover)] p-3">
      <div className="text-xs text-[var(--muted)]">{label}</div>
      <div className="mt-1 text-base font-semibold">{value}</div>
    </div>
  );
}
