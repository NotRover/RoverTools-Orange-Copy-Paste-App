import React from "react";
import { ClipboardIcon, DotGridIcon, NotesIcon } from "../../icons";
import "./ContentSegment.css";

export type ContentKind = "all" | "clipboard" | "notes";

const KINDS = [
  { kind: "all", label: "All items", Icon: DotGridIcon },
  { kind: "clipboard", label: "Clipboard only", Icon: ClipboardIcon },
  { kind: "notes", label: "Notes only", Icon: NotesIcon },
] as const;

/** Clipboard items, notes or both, as three icons: in the top bar for what the feed
 *  shows, and under "Share new items out" for what is shared. */
export const ContentSegment: React.FC<{
  label: string;
  value: ContentKind;
  onChange: (kind: ContentKind) => void;
}> = ({ label, value, onChange }) => (
  <div className="content-seg" role="group" aria-label={label}>
    <div
      className="content-seg-slider"
      style={{ transform: `translateX(${KINDS.findIndex((k) => k.kind === value) * 100}%)` }}
    />
    {KINDS.map(({ kind, label: name, Icon }) => (
      <button
        key={kind}
        type="button"
        className="content-seg-btn"
        aria-pressed={value === kind}
        aria-label={name}
        data-tooltip={name}
        data-tooltip-pos="below"
        onClick={() => onChange(kind)}
      >
        <Icon size="large" />
      </button>
    ))}
  </div>
);
