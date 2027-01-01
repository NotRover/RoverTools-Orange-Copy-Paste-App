import React from "react";
import type { IconProps } from "../../materialIcon";
import type { DisplayKind } from "../../types";
import { CardExpandIcon, CardPinIcon, CardStarIcon } from "../cardIcons";
import {
  CodeIcon,
  DocumentIcon,
  FileIcon,
  FilesIcon,
  FolderIcon,
  ImageIcon,
  KeyIcon,
  LinkIcon,
  NotesIcon,
  TextLinesIcon,
  VideoIcon,
} from "../icons";
import "./entryTypes.css";

export const PinIcon = <CardPinIcon />;
export const SaveIcon = <CardStarIcon />;

/* ── Icon + label maps ── */

const TYPE_ICONS = {
  text: TextLinesIcon,
  url: LinkIcon,
  html: CodeIcon,
  image: ImageIcon,
  video: VideoIcon,
  document: DocumentIcon,
  file: FileIcon,
  folder: FolderIcon,
  /** Several files in one entry. */
  files: FilesIcon,
  notes: NotesIcon,
  secret: KeyIcon,
} satisfies Record<DisplayKind, React.FC<IconProps>> & Record<string, React.FC<IconProps>>;

export type ItemType = keyof typeof TYPE_ICONS;

/** The order kinds are shown in where they are counted. Fixed rather than by count, so
 *  that nothing moves under the pointer when something is copied, and kinds with like
 *  colors stand apart. */
const KIND_ORDER = ["text", "image", "url", "html", "document", "folder", "video", "notes", "file"];
export const inKindOrder = (a: { key: ItemType }, b: { key: ItemType }) =>
  KIND_ORDER.indexOf(a.key) - KIND_ORDER.indexOf(b.key);

/** The icon of an item type, the same one wherever the type is named. */
export const TypeIcon: React.FC<IconProps & { type: ItemType }> = ({
  type,
  size = "small",
  ...rest
}) => {
  const Icon = TYPE_ICONS[type];
  return <Icon size={size} {...rest} />;
};

export const TYPE_LABELS: Record<DisplayKind, string> = {
  text: "Text",
  url: "URL",
  html: "Rich Text",
  image: "Image",
  video: "Video",
  document: "Doc",
  file: "File",
  folder: "Folder",
};

/* Plural nouns for a multi-file bundle. deriveDisplayKind already collapses an
   all-images/all-videos/all-folders bundle to that kind, so those read
   naturally; a mixed bundle stays "file" and reads as "N files". */
const BUNDLE_LABELS: Record<DisplayKind, string> = {
  text: "items",
  url: "links",
  html: "items",
  image: "images",
  video: "videos",
  document: "docs",
  file: "files",
  folder: "folders",
};

/* ── Pill component ── */

interface EntryTypePillProps {
  kind: DisplayKind;
  /** Files in the entry. When >1 the pill becomes a bundle chip: a stacked
   *  glyph and "N <plural>" instead of the single-kind icon and label. */
  count?: number;
  opens?: boolean;
}

/** A chip on a card. `opens` is for the first one on a card that opens on a click: it
 *  then has the arrows that say so, and passes its click on to the card. */
export const CardChip: React.FC<{
  className: string;
  opens?: boolean;
  tooltip?: string;
  children: React.ReactNode;
}> = ({ className, opens, tooltip, children }) =>
  opens ? (
    <button
      type="button"
      className={`${className} chip-opens`}
      data-tooltip={tooltip ?? "View"}
    >
      {children}
      <CardExpandIcon className="chip-opens-icon" />
    </button>
  ) : (
    <span className={className} data-tooltip={tooltip}>
      {children}
    </span>
  );

export const EntryTypePill: React.FC<EntryTypePillProps> = ({
  kind,
  count,
  opens,
}) => {
  const bundle = count != null && count > 1;
  return (
    <CardChip
      className={`type-pill type-pill--${kind}${bundle ? " type-pill--bundle" : ""}`}
      opens={opens}
    >
      <TypeIcon type={bundle ? "files" : kind} />
      <span className="type-pill-label">
        {bundle ? `${count} ${BUNDLE_LABELS[kind]}` : TYPE_LABELS[kind]}
      </span>
    </CardChip>
  );
};
