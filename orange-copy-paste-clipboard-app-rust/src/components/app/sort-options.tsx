import type React from "react";
import type { ClipboardEntry } from "../../types";
import { filePaths, htmlPlainText } from "../../types";
import { ArrowUpIcon, ArrowDownIcon, SortAZIcon, SortZAIcon, SquaresIcon } from "../icons";
import type { IconProps } from "../../materialIcon";
import { secretTitle } from "../entry-types/SecretContent";

export type SortMode = "newest" | "oldest" | "a-z" | "z-a" | "type";

export const SORT_OPTIONS: { id: SortMode; label: string; Icon: React.FC<IconProps> }[] = [
  { id: "newest", label: "Newest", Icon: ArrowUpIcon },
  { id: "oldest", label: "Oldest", Icon: ArrowDownIcon },
  { id: "a-z", label: "A to Z", Icon: SortAZIcon },
  { id: "z-a", label: "Z to A", Icon: SortZAIcon },
  { id: "type", label: "Type", Icon: SquaresIcon },
];

export const isSortMode = (v: unknown): v is SortMode =>
  SORT_OPTIONS.some((o) => o.id === v);

export function sortableText(e: ClipboardEntry): string {
  // A secret sorts by its name: its text is not in the window.
  if (e.secret) return secretTitle(e).toLowerCase();
  if (e.type === "text") return e.content.toLowerCase();
  if (e.type === "html") return htmlPlainText(e.content).toLowerCase();
  if (e.type === "file") {
    const paths = filePaths(e.content);
    return ((paths[0] ?? "").split(/[\\/]/).pop() ?? "").toLowerCase();
  }
  return "";
}
