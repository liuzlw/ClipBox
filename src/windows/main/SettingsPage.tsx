export function SettingsPage({ onBack }: { onBack: () => void; onToast: (message: string) => void }) {
  return (<div className="p-6 text-sm"><button onClick={onBack} className="text-[var(--accent)]">返回</button></div>);
}
