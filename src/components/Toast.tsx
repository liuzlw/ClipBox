export function Toast({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none absolute bottom-14 left-1/2 z-50 -translate-x-1/2 rounded-lg bg-black/80 px-3 py-1.5 text-xs text-white shadow-lg"
    >
      {message}
    </div>
  );
}
