import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ImageIcon, Type } from "lucide-react";
import type { ItemPreview } from "../lib/types";

export function Thumb({
  item,
  className = "",
}: {
  item: ItemPreview;
  className?: string;
}) {
  const [failed, setFailed] = useState(false);

  if (item.kind === "image" && item.thumbPath && !failed) {
    return (
      <img
        src={convertFileSrc(item.thumbPath)}
        alt=""
        loading="lazy"
        decoding="async"
        onError={() => setFailed(true)}
        className={`rounded object-cover ${className}`}
      />
    );
  }
  return (
    <div
      className={`flex items-center justify-center rounded bg-[var(--hover)] text-[var(--muted)] ${className}`}
    >
      {item.kind === "image" ? <ImageIcon size={16} /> : <Type size={16} />}
    </div>
  );
}
