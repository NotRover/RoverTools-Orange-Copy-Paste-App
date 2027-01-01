import React from "react";
import { fileKind, fileNameFromPath, isUrl } from "../../../../types";
import { TypeIcon } from "../../../entry-types/EntryTypePill";
import { looksLikeCode } from "./looksLikeCode";
import "./EntryCard.css";

/* What a card shows of its item. Each kind has its own look: a link names its site,
   code keeps its columns in a box, files are rows. The clipboard, the groups and the
   stand-in for a fast scroll all draw these. */

/** Where a link goes, and all of it. Null for text that is not a working link. */
export function linkParts(text: string): { site: string; address: string } | null {
  if (!isUrl(text)) return null;
  try {
    // From the parsed address: "https://bank.com@other.com" goes to other.com.
    return { site: new URL(text.trim()).host.replace(/^www\./, ""), address: text.trim() };
  } catch {
    return null;
  }
}

/** `shown` is the part of `text` the card has room for. */
export const TextContent: React.FC<{ text: string; shown: string }> = ({ text, shown }) => {
  const link = linkParts(text);
  if (link) {
    return (
      <div className="card-link">
        <span className="card-link-icon type-tint--url">
          <TypeIcon type="url" size="large" />
        </span>
        <span className="card-link-words">
          <b>{link.site}</b>
          <small>{link.address}</small>
        </span>
      </div>
    );
  }
  return <p className={`card-text${looksLikeCode(text) ? " card-text--code" : ""}`}>{shown}</p>;
};

const MAX_FILES = 3;

export const FileRows: React.FC<{ paths: string[]; missing?: ReadonlySet<string> }> = ({
  paths,
  missing,
}) => (
  <div className="card-files">
    {paths.slice(0, MAX_FILES).map((path) => {
      const kind = fileKind(path);
      const gone = missing?.has(path);
      return (
        <span
          key={path}
          className={`card-file type-tint--${kind}`}
          data-tooltip={gone ? "File no longer exists on disk" : undefined}
        >
          <TypeIcon type={kind} size="regular" />
          <span className="card-file-name">{fileNameFromPath(path)}</span>
          {gone && <span className="card-file-missing">missing</span>}
        </span>
      );
    })}
    {paths.length > MAX_FILES && (
      <span className="card-file card-file--more">{paths.length - MAX_FILES} more</span>
    )}
  </div>
);
