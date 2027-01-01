import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { ClipboardEntry } from "../../types";
import {
  deriveDisplayKind,
  fileCount,
  fileNameFromPath,
  filePaths,
  htmlPlainText,
  labelColor,
  thumbSrc,
} from "../../types";
import { TYPE_LABELS, TypeIcon } from "../entry-types/EntryTypePill";
import { SECRET_LABEL, secretTitle } from "../entry-types/SecretContent";
import { CardShareIcon, CardStarIcon } from "../cardIcons";
import { TrashIcon } from "../icons";
import { LabelIcon } from "../LabelIcon";
import { Button, IconButton } from "../../design/Button";
import type { IconSize } from "../../materialIcon";
import "./popupParts.css";

/* What the copy and the paste popup share: how an item is named, marked and labelled
 * in them. The window's own logic is in CopyPopup.tsx and PastePopup.tsx. */

/** The one label the app treats specially. */
export const SAVED = "Saved";

/** An item's words, as shown and as searched. A secret is its name: its hidden text
 *  never comes here. */
export function entryText(entry: ClipboardEntry): string {
  if (entry.secret) return secretTitle(entry);
  if (entry.type === "html") return htmlPlainText(entry.content);
  if (entry.type === "file") return filePaths(entry.content).map(fileNameFromPath).join(", ");
  if (entry.type === "image") return entry.name ?? "Image";
  return entry.content;
}

/** The start of them, on one line. */
export const entryLine = (entry: ClipboardEntry) =>
  entryText(entry).slice(0, 200).replace(/\s+/g, " ").trim();

const tint = (entry: ClipboardEntry) =>
  `type-tint--${entry.secret ? "secret" : deriveDisplayKind(entry)}`;

const Icon: React.FC<{ entry: ClipboardEntry; size: IconSize }> = ({ entry, size }) => (
  <TypeIcon
    type={entry.secret ? "secret" : fileCount(entry) > 1 ? "files" : deriveDisplayKind(entry)}
    size={size}
  />
);

export function typeName(entry: ClipboardEntry): string {
  if (entry.secret) return "Secret";
  const files = fileCount(entry);
  return files > 1 ? `${files} files` : TYPE_LABELS[deriveDisplayKind(entry)];
}

/** How long a text is. Not said of a secret. */
export function lengthOf(entry: ClipboardEntry): string | null {
  if (entry.secret || (entry.type !== "text" && entry.type !== "html")) return null;
  const n = entryText(entry).length;
  return `${n.toLocaleString("en-US")} character${n === 1 ? "" : "s"}`;
}

/** The type of an item on a tile of its color, or a small picture of an image. */
export const EntryMark: React.FC<{ entry: ClipboardEntry; large?: boolean; src?: string }> = ({
  entry,
  large = false,
  src = entry.type === "image" && entry.content ? thumbSrc(entry, convertFileSrc) : undefined,
}) => (
  <span className={`pop-mark ${tint(entry)}${large ? " pop-mark--large" : ""}`}>
    {src ? <img src={src} alt="" loading="lazy" decoding="async" draggable={false} /> : <Icon entry={entry} size={large ? "xlarge" : "large"} />}
  </span>
);

/** The icon of its type alone. */
export const EntryIcon: React.FC<{ entry: ClipboardEntry; size?: IconSize }> = ({
  entry,
  size = "regular",
}) => (
  <span className={`pop-type ${tint(entry)}`}>
    <Icon entry={entry} size={size} />
  </span>
);

/** The delete button, with its word where the buttons beside it have theirs. */
export const DeleteButton: React.FC<{
  words: boolean;
  size?: "small" | "regular";
  disabled?: boolean;
  onClick: () => void;
}> = ({ words, size = "regular", disabled, onClick }) =>
  words ? (
    <Button kind="danger" size={size} disabled={disabled} onClick={onClick}>
      <TrashIcon size="regular" />
      Delete
    </Button>
  ) : (
    <IconButton kind="danger" size={size} label="Delete" disabled={disabled} onClick={onClick}>
      <TrashIcon size="regular" />
    </IconButton>
  );

export interface SharedGroup {
  id: string;
  name: string;
  /** Its key has not arrived, so the share goes out later. */
  waiting: boolean;
}

/** Where an item belongs: Saved, its labels, the groups it is in. Past `max` they are
 *  counted, and the count names them. */
export const EntryChips: React.FC<{
  entry: ClipboardEntry;
  groups?: SharedGroup[];
  max?: number;
}> = ({ entry, groups = [], max = 2 }) => {
  const chips: { name: string; node: React.ReactNode }[] = [];
  if (entry.labels.includes(SAVED)) {
    chips.push({
      name: SAVED,
      node: <span className="pop-chip pop-chip--good"><CardStarIcon />{SAVED}</span>,
    });
  }
  for (const name of entry.labels.filter((l) => l !== SAVED && l !== SECRET_LABEL)) {
    const { fg, bg } = labelColor(name);
    chips.push({
      name,
      node: (
        <span className="pop-chip" style={{ color: fg, background: bg }}>
          <LabelIcon name={name} size="small" />
          <span className="pop-cut">{name}</span>
        </span>
      ),
    });
  }
  for (const g of groups) {
    chips.push({
      name: g.waiting ? `${g.name} (waiting)` : g.name,
      node: (
        <span
          className={`pop-chip${g.waiting ? "" : " pop-chip--good"}`}
          data-tooltip={g.waiting ? "Goes out when this group's key arrives" : undefined}
        >
          <CardShareIcon />
          <span className="pop-cut">{g.name}</span>
        </span>
      ),
    });
  }
  if (chips.length === 0) return null;
  const rest = chips.slice(max);
  return (
    <span className="pop-chips">
      {chips.slice(0, max).map((c) => <React.Fragment key={c.name}>{c.node}</React.Fragment>)}
      {rest.length > 0 && (
        <span className="pop-chip" data-tooltip={rest.map((c) => c.name).join(", ")}>
          +{rest.length}
        </span>
      )}
    </span>
  );
};
