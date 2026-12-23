import type { ClipboardEntry } from "../../types";

function same(a: ClipboardEntry, b: ClipboardEntry): boolean {
  return (
    a.type === b.type &&
    a.content === b.content &&
    a.timestamp === b.timestamp &&
    a.pinned === b.pinned &&
    a.label === b.label &&
    !!a.encrypted === !!b.encrypted &&
    a.groups.length === b.groups.length &&
    a.groups.every((g, i) => g === b.groups[i]) &&
    a.secret?.token === b.secret?.token &&
    a.secret?.prefix === b.secret?.prefix &&
    a.secret?.tail === b.secret?.tail &&
    !a.secret === !b.secret
  );
}

/**
 * A freshly read history, with every unchanged entry swapped for the object
 * already held, and the held list itself when nothing changed. The app re-reads
 * the whole history each time its window gets focus; without this every card,
 * filter and sort would run again for nothing.
 */
export function reuseEntries(
  held: ClipboardEntry[],
  read: ClipboardEntry[],
): ClipboardEntry[] {
  const byId = new Map(held.map((e) => [e.id, e]));
  let changed = held.length !== read.length;
  const next = read.map((e, i) => {
    const old = byId.get(e.id);
    const kept = old && same(old, e) ? old : e;
    if (kept !== held[i]) changed = true;
    return kept;
  });
  return changed ? next : held;
}
