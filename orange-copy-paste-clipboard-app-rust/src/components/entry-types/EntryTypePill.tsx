import React from "react";
import type { DisplayKind } from "../../types";
import {
  CardCodeIcon,
  CardDocumentIcon,
  CardFileIcon,
  CardFilesIcon,
  CardFolderIcon,
  CardImageIcon,
  CardLinkIcon,
  CardPinIcon,
  CardStarIcon,
  CardTextIcon,
  CardVideoIcon,
} from "../cardIcons";
import "./entryTypes.css";

/* ── SVG icons (9×9 for pills, but scalable via viewBox) ── */

export const ImageIcon = <CardImageIcon />;
export const FileIcon = <CardFileIcon />;
const TextIcon = <CardTextIcon />;
const VideoIcon = <CardVideoIcon />;
const LinkIcon = <CardLinkIcon />;
const DocumentIcon = <CardDocumentIcon />;
const FolderIcon = <CardFolderIcon />;
const HtmlIcon = <CardCodeIcon />;
const FilesStack = <CardFilesIcon />;
export const PinIcon = <CardPinIcon />;
export const SaveIcon = <CardStarIcon />;

/* ── Icon + label maps ── */

export const TYPE_ICONS: Record<DisplayKind, React.ReactNode> = {
  text: TextIcon,
  url: LinkIcon,
  html: HtmlIcon,
  image: ImageIcon,
  video: VideoIcon,
  document: DocumentIcon,
  file: FileIcon,
  folder: FolderIcon,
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
      {bundle ? FilesStack : TYPE_ICONS[kind]}
      <span className="type-pill-label">
        {bundle ? `${count} ${BUNDLE_LABELS[kind]}` : TYPE_LABELS[kind]}
      </span>
    </span>
  );
};
