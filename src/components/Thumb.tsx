import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { FileText, ImageIcon, Link2 } from "lucide-react";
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
        className={`rounded-lg object-cover ${className}`}
      />
    );
  }
  const link = /^https?:\/\//i.test(item.preview.trimStart());
  const Icon = item.kind === "image" ? ImageIcon : link ? Link2 : FileText;
  return (
    <div
      className={`clip-icon ${link ? "link" : item.kind} ${className}`}
    >
      <Icon size={18} />
    </div>
  );
}
