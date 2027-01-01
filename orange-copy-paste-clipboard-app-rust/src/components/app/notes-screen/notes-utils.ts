// ── Utility functions for notes processing and formatting ──────────────────

import { truncateText } from "../../../types";
import { extractPlainText, firstBlock, hasRenderableContent } from "./editor-engine";

/** Plain text of an HTML clipboard entry. Parsed into a detached document:
 *  setting innerHTML on an element of the live document starts image loads
 *  and runs their inline handlers, and the HTML here is whatever page the
 *  user happened to copy from. */
export function stripHtml(html: string): string {
  const doc = new DOMParser().parseFromString(html, "text/html");
  return doc.body.textContent ?? "";
}

export function deriveNoteTitle(rawTitle: string, rawContent: string): string {
  const fromTitle = rawTitle.trim();
  if (fromTitle) return fromTitle;

  const fromContent = firstBlock(rawContent)?.line || extractPlainText(rawContent ?? "");
  if (fromContent) return truncateText(fromContent, 54);

  return "New note";
}

/** The longest first line that still works as a title, in characters. */
const TITLE_LINE_MAX = 100;

/** What a card shows of a note. Without a title of its own a short first line takes
 *  that place, and a note that starts with anything else has none. `from` is the first
 *  block under the title, so no line is there twice, and null when nothing is left. */
export function cardText(
  rawTitle: string,
  rawContent: string,
): { title: string | null; from: number | null } {
  const own = rawTitle.trim();
  const first = firstBlock(rawContent);
  if (!first) return { title: own || "New note", from: null };
  const { index, line, last } = first;
  const isTitle = !!line && (own ? line === own : line.length <= TITLE_LINE_MAX);
  if (isTitle) return { title: line, from: last ? null : index + 1 };
  return { title: own || null, from: index };
}

/** Anything worth keeping: text, or an image, table, rule or embed. */
export function hasMeaningfulContent(rawContent: string): boolean {
  return hasRenderableContent(rawContent ?? "");
}

export function isNoteExpandable(note: { content: string }): boolean {
  return extractPlainText(note.content ?? "").length > 180;
}
