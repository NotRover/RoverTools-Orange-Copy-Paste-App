import React from "react";
import { ClipboardIcon, DotGridIcon, NotesIcon } from "../../icons";
import { IconSwitch } from "../../../design/Fields";

export type ContentKind = "all" | "clipboard" | "notes";

const KINDS = [
  { value: "all", name: "All items", icon: <DotGridIcon size="large" /> },
  { value: "clipboard", name: "Clipboard only", icon: <ClipboardIcon size="large" /> },
  { value: "notes", name: "Notes only", icon: <NotesIcon size="large" /> },
] as const;

/** Clipboard items, notes or both, as three icons: in the top bar for what the feed
 *  shows, and under "Share new items out" for what is shared. */
export const ContentSegment: React.FC<{
  label: string;
  value: ContentKind;
  onChange: (kind: ContentKind) => void;
}> = (props) => <IconSwitch options={KINDS} {...props} />;
