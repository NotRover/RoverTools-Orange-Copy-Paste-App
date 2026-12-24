import { useMemo } from "react";

interface SelectableItem {
  id: string;
  pinned: boolean;
  labels: string[];
}

/**
 * Derived bulk-selection state shared by the clipboard and notes screens:
 * whether every selected item is pinned / saved, and the labels common to all
 * of them (for the bulk label-toggle UI). Memoised on the item list + selection.
 */
export function useSelectionSummary<T extends SelectableItem>(
  items: T[],
  selectedIds: Set<string>,
): { allPinned: boolean; allSaved: boolean; commonLabels: string[] } {
  return useMemo(() => {
    if (selectedIds.size === 0) {
      return { allPinned: false, allSaved: false, commonLabels: [] };
    }
    const selected = items.filter((i) => selectedIds.has(i.id));
    if (selected.length === 0) {
      return { allPinned: false, allSaved: false, commonLabels: [] };
    }
    const allPinned = selected.every((i) => i.pinned);
    const allSaved = selected.every((i) => i.labels.includes("Saved"));
    const commonLabels = [...new Set(selected[0].labels)].filter((g) =>
      selected.every((i) => i.labels.includes(g)),
    );
    return { allPinned, allSaved, commonLabels };
  }, [items, selectedIds]);
}
