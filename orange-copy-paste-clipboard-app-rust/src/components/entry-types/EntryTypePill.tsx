import React from "react";
import type { IconProps } from "../../materialIcon";
import type { DisplayKind } from "../../types";
import { CardPinIcon, CardStarIcon } from "../cardIcons";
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
}

export const EntryTypePill: React.FC<EntryTypePillProps> = ({
  kind,
  count,
}) => {
  const bundle = count != null && count > 1;
  return (
    <span
      className={`type-pill type-pill--${kind}${bundle ? " type-pill--bundle" : ""}`}
    >
      <TypeIcon type={bundle ? "files" : kind} />
      <span className="type-pill-label">
        {bundle ? `${count} ${BUNDLE_LABELS[kind]}` : TYPE_LABELS[kind]}
      </span>
    </span>
  );
};
