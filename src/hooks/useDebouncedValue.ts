import { useEffect, useState } from "react";

export function useDebouncedValue<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer: ReturnType<typeof setTimeout> = globalThis.setTimeout(
      () => setDebounced(value),
      delay,
    );
    return () => globalThis.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}
