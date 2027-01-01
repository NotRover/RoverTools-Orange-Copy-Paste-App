import { sharedNow } from "../../../clock";
import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Button } from "../../../design/Button";
import type { ClipboardEntry } from "../../../types";
import { EntryCard } from "./entry-card/EntryCard";
import {
  useSearchFilter,
  FilterDropdown,
  NoResults,
} from "./search-filter/SearchFilter";
import { ActiveFilterStrip } from "./search-filter/FilterParts";
import {
  isInCloud,
  useEntrySyncStates,
  useSyncBadgesVisible,
} from "../../../hooks/useEntrySyncStates";
import { useEntryOwners } from "../../../hooks/useEntryOwners";
import { useSecretMatches } from "../../../hooks/useSecretMatches";
import { useSearchHighlight } from "../../../hooks/useSearchHighlight";
import { setCloudCopy } from "../../../hooks/cloudActions";
import { useStickySet } from "../../../hooks/useSticky";
import {
  useGroupShares,
  useRemoteEntryKeys,
} from "../../../hooks/useGroupShares";
import { clickEndsSelection, useMultiSelect } from "../../../hooks/useMultiSelect";
import { useClickOutside } from "../../../hooks/useClickOutside";
import { useLayoutTransition } from "../../../hooks/useLayoutTransition";
import { useSelectionSummary } from "../../../hooks/useSelectionSummary";
import BulkActionsBar from "./bulk-actions/BulkActionsBar";
import EntryViewer from "./entry-viewer/EntryViewer";
import { BackToTop } from "../../common/BackToTop";
import StatusPill from "../status-pill/StatusPill";
import { useCardClickAction } from "../../../hooks/useCardClickAction";
import { sortableText } from "../sort-options";
import { isSortMode, type SortMode } from "../sort-options";
import { JoinedButtons } from "../../../design/Button";
import Topbar, {
  SortDropdown,
  LayoutSegment,
  LabelsButton,
} from "../topbar/Topbar";
import { CLIPBOARD_LAYOUTS, type ClipboardLayout } from "../topbar/Topbar";
import { ClipboardIcon, ChevronDownIcon, MultiSelectIcon, TrashIcon } from "../../icons";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import { SteadyScroll } from "../../common/SteadyScroll";
import { VirtualColumns } from "../../common/VirtualColumns";
import { ColumnStore } from "../../common/columnFill";
import { estimateCardHeight } from "./entry-card/cardHeight";
import { MovingCard } from "./entry-card/MovingCard";
import { useImageSizes } from "../../../hooks/useImageSizes";
import { useMediaQuery } from "../../../hooks/useMediaQuery";
import "./ClipboardScreen.css";
import { keysLabel, useHotkeys } from "../../../hooks/useHotkeys";

// Layout & sort types

const TYPE_ORDER: Record<string, number> = { text: 0, file: 1, image: 2 };

function applySortWithinGroup(
  entries: ClipboardEntry[],
  sort: SortMode,
): ClipboardEntry[] {
  if (sort === "newest") return entries;
  const sorted = [...entries];
  switch (sort) {
    case "oldest":
      sorted.sort((a, b) => a.timestamp - b.timestamp);
      break;
    case "a-z":
      sorted.sort((a, b) => sortableText(a).localeCompare(sortableText(b)));
      break;
    case "z-a":
      sorted.sort((a, b) => sortableText(b).localeCompare(sortableText(a)));
      break;
    case "type":
      sorted.sort(
        (a, b) => (TYPE_ORDER[a.type] ?? 9) - (TYPE_ORDER[b.type] ?? 9),
      );
      break;
  }
  return sorted;
}

// Day grouping helpers

function toLocalDateKey(ts: number): string {
  const d = new Date(ts);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

function dayLabel(key: string): string {
  const todayKey = toLocalDateKey(sharedNow());
  const yesterdayKey = toLocalDateKey(sharedNow() - 86_400_000);
  if (key === todayKey) return "Today";
  if (key === yesterdayKey) return "Yesterday";
  const [year, month, day] = key.split("-").map(Number);
  const d = new Date(year, month, day);
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function daySubtitle(key: string): string {
  const [year, month, day] = key.split("-").map(Number);
  const d = new Date(year, month, day);
  return d.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

// Start-of-day timestamp for a day key — used to order the day buckets.
function dayStartMs(key: string): number {
  const [year, month, day] = key.split("-").map(Number);
  return new Date(year, month, day).getTime();
}

interface DayGroup {
  key: string;
  label: string;
  subtitle: string;
  entries: ClipboardEntry[];
}

function groupByDay(entries: ClipboardEntry[]): DayGroup[] {
  const map = new Map<string, ClipboardEntry[]>();
  for (const e of entries) {
    const k = toLocalDateKey(e.timestamp);
    if (!map.has(k)) map.set(k, []);
    map.get(k)!.push(e);
  }
  return Array.from(map.entries()).map(([key, entries]) => ({
    key,
    label: dayLabel(key),
    subtitle: daySubtitle(key),
    entries,
  }));
}

const entryId = (e: ClipboardEntry) => e.id;

// Clipboard Screen

interface ClipboardScreenProps {
  entries: ClipboardEntry[];
  /** An entry another screen opened. `onOpenedDone` goes back there. */
  openedId?: string;
  onOpenedDone?: () => void;
  onOpenGuide?: () => void;
  onCopy: (id: string) => void;
  onDelete: (id: string) => void;
  onPin: (id: string, shouldPin: boolean) => Promise<boolean>;
  onClearAll?: () => void;
  /** User-defined label names. */
  availableLabels: string[];
  onAddLabel: (name: string) => void;
  onDeleteLabel: (name: string) => void;
  onRenameLabel: (oldName: string, newName: string) => void;
  onSetLabels: (id: string, labels: string[]) => void;
  /** Bulk operations */
  onBulkDelete?: (ids: string[]) => void;
  onBulkCopy?: (ids: string[]) => void;
  onBulkPin?: (ids: string[]) => void;
  onBulkUnpin?: (ids: string[]) => void;
  onBulkSave?: (ids: string[]) => void;
  onBulkUnsave?: (ids: string[]) => void;
  onBulkAddLabel?: (ids: string[], label: string) => void;
  onBulkRemoveLabel?: (ids: string[], label: string) => void;
  /** IDs of the entries currently in the OS clipboard (several after a bulk copy). */
  activeClipboardIds?: string[];
}

const NO_IDS: string[] = [];

const ClipboardScreen: React.FC<ClipboardScreenProps> = ({
  entries,
  openedId,
  onOpenedDone,
  onOpenGuide,
  onCopy,
  onDelete,
  onPin,
  onClearAll,
  availableLabels,
  onAddLabel,
  onDeleteLabel,
  onRenameLabel,
  onSetLabels,
  onBulkDelete,
  onBulkCopy,
  onBulkPin,
  onBulkUnpin,
  onBulkSave,
  onBulkUnsave,
  onBulkAddLabel,
  onBulkRemoveLabel,
  activeClipboardIds = NO_IDS,
}) => {
  const hotkeys = useHotkeys();
  const { layout, fading, selectLayout } = useLayoutTransition<ClipboardLayout>(
    "sc-layout",
    CLIPBOARD_LAYOUTS,
  );
  const [sort, setSort] = useState<SortMode>(() => {
    const v = localStorage.getItem("sc-sort");
    return isSortMode(v) ? v : "newest";
  });
  // Which day sections are rolled up, kept across screen switches.
  const [collapsed, setCollapsed] = useStickySet("sc-collapsed-days");

  const viewportRef = useRef<HTMLDivElement>(null);

  // The entry being read in full, if any. Held as an id rather than the entry
  // so a live update (a label change, a sync badge) reaches the open panel.
  const [viewingId, setViewingId] = useState<string | null>(openedId ?? null);
  const viewingEntry = viewingId
    ? (entries.find((e) => e.id === viewingId) ?? null)
    : null;
  const listShown = viewingEntry === null;
  // Closed, or deleted from its own view.
  const openedDone = openedId !== undefined && listShown;
  useEffect(() => {
    if (openedDone) onOpenedDone?.();
  }, [openedDone, onOpenedDone]);

  // The viewer replaces the list, so its scroller comes back at the top. Keep
  // the offset it had and put it back before the list paints. `columnStore`
  // lives in this component and survives, so the list comes back at the same
  // length and the offset lands on the same card.
  const [columnStore] = useState(() => new ColumnStore());
  const imageSizes = useImageSizes(entries);
  const listScrollTop = useRef(0);
  const openViewer = useCallback((id: string) => {
    listScrollTop.current = viewportRef.current?.scrollTop ?? 0;
    setViewingId(id);
  }, []);
  useLayoutEffect(() => {
    if (listShown) viewportRef.current?.scrollTo({ top: listScrollTop.current });
  }, [listShown]);

  // Search & filter (delegated to sub-component). The cloud context is built
  // below, after the sync hooks — see `cloudFilterContext`.

  // Multi-select state
  const multiSelect = useMultiSelect();

  // Per-entry sync state, keyed "clipboard:{id}". Kept out of the entry model.
  // The badge preference only hides the badge; the menu and the filters still
  // need to know what is actually on the server.
  const entrySyncStates = useEntrySyncStates();
  const entryOwners = useEntryOwners();
  const syncBadgesVisible = useSyncBadgesVisible();
  const clickAction = useCardClickAction();
  const groupShares = useGroupShares();

  // Sharing a secret by hand asks first: members of the group can show it.
  // Taking one out of a group, and every other item, goes straight through.
  const [secretShare, setSecretShare] = useState<{
    entryId: string;
    groupId: string;
  } | null>(null);
  // Read through a ref so the callback, a prop of every card, stays the same.
  const shareStateRef = useRef({ entries, groupShares });
  shareStateRef.current = { entries, groupShares };
  const toggleEntryGroup = useCallback(
    (entryId: string, groupId: string) => {
      const { entries, groupShares } = shareStateRef.current;
      const entry = entries.find((e) => e.id === entryId);
      const adding = !groupShares.shares[`clipboard:${entryId}`]?.includes(
        groupId,
      );
      if (entry?.secret && adding) setSecretShare({ entryId, groupId });
      else groupShares.toggle("clipboard", entryId, groupId);
    },
    [],
  );
  const secretShareGroup = secretShare
    ? groupShares.groups.find((sp) => sp.id === secretShare.groupId)?.name
    : undefined;

  const remoteKeys = useRemoteEntryKeys();

  const toggleEntryCloud = useCallback((entryId: string, upload: boolean) => {
    void setCloudCopy([entryId], "clipboard", upload);
  }, []);

  // Secrets matched on their hidden text, by Rust. Fed back into the filter
  // context once the search hook has the query (it owns that state).
  const [secretHits, setSecretHits] = useState<ReadonlySet<string>>(() => new Set());
  const cloudFilterContext = useMemo(
    () => ({
      secretHits,
      syncStates: entrySyncStates,
      shares: groupShares.shares,
      remoteKeys,
      groups: groupShares.groups,
      signedIn: groupShares.signedIn,
    }),
    [
      secretHits,
      entrySyncStates,
      groupShares.shares,
      remoteKeys,
      groupShares.groups,
      groupShares.signedIn,
    ],
  );

  const sf = useSearchFilter(entries, cloudFilterContext);
  const liveSecretHits = useSecretMatches(sf.searchQuery, entries);
  useEffect(() => setSecretHits(liveSecretHits), [liveSecretHits]);

  // Day groups: entries sorted within each day, and the day buckets themselves
  // ordered by date — oldest-first only for the "oldest" sort, newest-first for
  // every other mode. Memoised so grouping/sorting only recomputes when the
  // filtered set or sort mode changes.
  const dayGroups = useMemo(() => {
    const labels = groupByDay(sf.filteredEntries).map((g) => ({
      ...g,
      entries: applySortWithinGroup(g.entries, sort),
    }));
    const dir = sort === "oldest" ? 1 : -1;
    labels.sort((a, b) => (dayStartMs(a.key) - dayStartMs(b.key)) * dir);
    return labels;
  }, [sf.filteredEntries, sort]);

  // Flat list of all filtered entry IDs (respecting sort order) for range /
  // select-all. Covers the whole filtered set, not just the mounted cards.
  // What a clear would actually take out: pinned and Saved entries survive it,
  // so counting the whole list would promise more than the button delivers.
  const clearableCount = useMemo(
    () =>
      entries.filter((e) => !e.pinned && !e.labels.includes("Saved")).length,
    [entries],
  );

  const allVisibleIds = useMemo(
    () => dayGroups.flatMap((g) => g.entries.map((e) => e.id)),
    [dayGroups],
  );

  const wide = useMediaQuery("(min-width: 700px)");
  const columns = layout === "single" ? 1 : layout === "tiles" && wide ? 3 : 2;
  const estimateHeight = useCallback(
    (e: ClipboardEntry, width: number) =>
      estimateCardHeight(e, width, imageSizes.get(e.id)),
    [imageSizes],
  );
  // An image whose size is not in yet is marked, so its day is laid out again
  // when it is.
  const cardSignature = useCallback(
    (e: ClipboardEntry) =>
      e.type === "image" && !imageSizes.has(e.id) ? `${e.id}?` : e.id,
    [imageSizes],
  );

  // Scroll to the top when the view changes — a new search, filter, or sort.
  // Data-only updates (new copies, pin toggles) keep the scrolled position.
  const viewKey = useMemo(
    () =>
      JSON.stringify([
        sf.searchQuery.trim(),
        [...sf.selectedKinds],
        sf.pinnedOnly,
        sf.dateAfter,
        sf.dateBefore,
        [...sf.selectedFilterLabels],
        sort,
      ]),
    [
      sf.searchQuery,
      sf.selectedKinds,
      sf.pinnedOnly,
      sf.dateAfter,
      sf.dateBefore,
      sf.selectedFilterLabels,
      sort,
    ],
  );
  useEffect(() => {
    viewportRef.current?.scrollTo({ top: 0 });
  }, [viewKey]);

  // Stable range-select handler: reads the latest id list from a ref so the
  // callback identity never changes (keeps EntryCard's memoisation intact).
  const allVisibleIdsRef = useRef(allVisibleIds);
  allVisibleIdsRef.current = allVisibleIds;
  const handleRangeSelect = useCallback(
    (id: string) => multiSelect.selectRange(id, allVisibleIdsRef.current),
    [multiSelect.selectRange],
  );

  // Prune stale selections when entries change
  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    const activeIds = new Set(entries.map((e) => e.id));
    multiSelect.pruneStaleIds(activeIds);
  }, [entries, multiSelect.isSelecting]);

  // Exit multi-select on Escape, or on a click anywhere but a card or the bar
  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") multiSelect.exitSelectMode();
    };
    const onDown = (e: MouseEvent) => {
      if (clickEndsSelection(e)) multiSelect.exitSelectMode();
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onDown);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onDown);
    };
  }, [multiSelect.isSelecting]);

  // Bulk-selection state (common labels, all-pinned, all-saved) for the toolbar.
  const { allPinned, allSaved, commonLabels } = useSelectionSummary(
    entries,
    multiSelect.selectedIds,
  );

  // Groups every selected entry is already in, so one click can share the
  // whole selection or take it back out.
  const commonGroupIds = useMemo(() => {
    const ids = [...multiSelect.selectedIds];
    if (ids.length === 0) return [];
    const first = groupShares.shares[`clipboard:${ids[0]}`] ?? [];
    return first.filter((groupId) =>
      ids.every((id) =>
        (groupShares.shares[`clipboard:${id}`] ?? []).includes(groupId),
      ),
    );
  }, [multiSelect.selectedIds, groupShares.shares]);

  // Cloud and group actions only ever apply to entries we wrote: rows are keyed
  // by owner, so a push or a tombstone for someone else's entry is a no-op that
  // would still be counted in the toast.
  const selectedOwnIds = useMemo(
    () =>
      [...multiSelect.selectedIds].filter(
        (id) => !remoteKeys.has(`clipboard:${id}`),
      ),
    [multiSelect.selectedIds, remoteKeys],
  );

  // Bulk copy is context-aware: an all-text selection joins into one block, an
  // all file/image selection becomes one multi-file copy. The two cannot share
  // the clipboard cleanly, so a mixed selection disables the Copy chip and says
  // which kinds clash. `undefined` means the chip is enabled.
  const copyDisabledReason = useMemo<string | undefined>(() => {
    const sel = entries.filter((e) => multiSelect.selectedIds.has(e.id));
    if (sel.length === 0) return "Select entries to copy";
    const hasText = sel.some((e) => e.type === "text" || e.type === "html");
    const hasImage = sel.some((e) => e.type === "image");
    const hasFile = sel.some((e) => e.type === "file");
    if (hasText && (hasImage || hasFile)) {
      const other =
        hasImage && hasFile ? "files and images" : hasImage ? "images" : "files";
      return `Text can't be copied together with ${other}. Select one kind.`;
    }
    return undefined;
  }, [entries, multiSelect.selectedIds]);

  const toggleDay = (key: string) => {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  // Close filter dropdown on outside click
  useClickOutside(sf.filterRef, sf.filtersOpen, () => sf.setFiltersOpen(false));

  // Matches are painted over the list, or the open entry, wherever they fall.
  const [highlightRoot, setHighlightRoot] = useState<HTMLDivElement | null>(null);
  useSearchHighlight(highlightRoot, sf.searchQuery);

  // The viewer takes the whole screen: the toolbar above it is search and
  // sorting for a list that is not on screen. Falls back to the list on its own
  // if the entry goes away underneath it (deleted here, or a tombstone synced
  // in from another device).
  if (viewingEntry) {
    return (
      <div className="clipboard-screen-root" ref={setHighlightRoot}>
        <EntryViewer
          entry={viewingEntry}
          onClose={() => setViewingId(null)}
          onCopy={onCopy}
          isInClipboard={activeClipboardIds.includes(viewingEntry.id)}
          syncState={
            syncBadgesVisible
              ? entrySyncStates[`clipboard:${viewingEntry.id}`]
              : undefined
          }
          owner={entryOwners[`clipboard:${viewingEntry.id}`]}
          onDelete={onDelete}
          onPin={onPin}
          onSetLabels={onSetLabels}
          onAddLabel={onAddLabel}
          availableLabels={availableLabels}
          groups={groupShares.groups}
          signedIn={groupShares.signedIn}
          itemGroupIds={groupShares.shares[`clipboard:${viewingEntry.id}`]}
          onToggleGroup={
            remoteKeys.has(`clipboard:${viewingEntry.id}`)
              ? undefined
              : (groupId) =>
                  toggleEntryGroup(viewingEntry.id, groupId)
          }
          inCloud={isInCloud(entrySyncStates[`clipboard:${viewingEntry.id}`])}
          onToggleCloud={
            remoteKeys.has(`clipboard:${viewingEntry.id}`)
              ? undefined
              : (upload) => toggleEntryCloud(viewingEntry.id, upload)
          }
        />
      </div>
    );
  }

  if (entries.length === 0) {
    return (
      <div className="empty-state">
        <ClipboardIcon size="screen" className="empty-icon" />
        <p className="empty-title">No clipboard history yet</p>
        <p className="empty-subtitle">
          Press <strong>{keysLabel(hotkeys.copy.keys)}</strong> to capture anything here.
        </p>
        {onOpenGuide && <Button onClick={onOpenGuide}>Open the guide</Button>}
      </div>
    );
  }

  return (
    <div className="clipboard-screen-root" ref={setHighlightRoot}>
      <ConfirmDeleteDialog
        open={secretShare !== null}
        title="Share a secret?"
        message={`Members of ${secretShareGroup ?? "this group"} will be able to show it.`}
        confirmLabel="Share"
        noOptOut
        onCancel={() => setSecretShare(null)}
        onConfirm={() => {
          if (secretShare)
            groupShares.toggle("clipboard", secretShare.entryId, secretShare.groupId);
          setSecretShare(null);
        }}
      />
      <Topbar
        searchQuery={sf.searchQuery}
        onSearchChange={sf.setSearchQuery}
        searchInputRef={sf.searchInputRef}
        leftSlot={
          <>
            <JoinedButtons>
              <SortDropdown
                sort={sort}
                onSortChange={(s) => {
                  setSort(s);
                  localStorage.setItem("sc-sort", s);
                }}
              />
              <FilterDropdown sf={sf} availableLabels={availableLabels} />
            </JoinedButtons>
          </>
        }
        rightSlot={
          <>
            <LayoutSegment
              layout={layout}
              onLayoutChange={selectLayout}
              showSingle
            />

            <JoinedButtons>
              <div className="bulk-select-wrap">
                <button
                  className={`cs-tb-btn${multiSelect.isSelecting ? " cs-tb-btn--active" : ""}`}
                  onClick={() => {
                    document.dispatchEvent(new Event("tooltip:hide"));
                    multiSelect.isSelecting
                      ? multiSelect.exitSelectMode()
                      : multiSelect.enterSelectMode();
                  }}
                  data-tooltip={
                    multiSelect.isSelecting
                      ? multiSelect.selectedCount > 0
                        ? `${multiSelect.selectedCount} selected`
                        : "Exit selection"
                      : "Select entries"
                  }
                  data-tooltip-pos="below"
                >
                  <MultiSelectIcon size="large" />
                  {multiSelect.isSelecting && multiSelect.selectedCount > 0 && (
                    <span className="cs-tb-badge">
                      {multiSelect.selectedCount}
                    </span>
                  )}
                </button>

                {multiSelect.isSelecting && (
                  <BulkActionsBar
                    selectedCount={multiSelect.selectedCount}
                    totalCount={entries.length}
                    onSelectAll={() => multiSelect.selectAll(allVisibleIds)}
                    onDeselectAll={multiSelect.deselectAll}
                    onExitSelectMode={multiSelect.exitSelectMode}
                    onBulkCopy={() => {
                      if (onBulkCopy) onBulkCopy([...multiSelect.selectedIds]);
                    }}
                    copyDisabledReason={copyDisabledReason}
                    onBulkDelete={() => {
                      if (onBulkDelete) {
                        onBulkDelete([...multiSelect.selectedIds]);
                        multiSelect.exitSelectMode();
                      }
                    }}
                    allPinned={allPinned}
                    onBulkTogglePin={() => {
                      if (allPinned) {
                        if (onBulkUnpin)
                          onBulkUnpin([...multiSelect.selectedIds]);
                      } else {
                        if (onBulkPin) onBulkPin([...multiSelect.selectedIds]);
                      }
                    }}
                    allSaved={allSaved}
                    onBulkToggleSave={() => {
                      if (allSaved) {
                        if (onBulkUnsave)
                          onBulkUnsave([...multiSelect.selectedIds]);
                      } else {
                        if (onBulkSave) onBulkSave([...multiSelect.selectedIds]);
                      }
                    }}
                    onBulkAddLabel={(label) => {
                      if (onBulkAddLabel)
                        onBulkAddLabel([...multiSelect.selectedIds], label);
                    }}
                    onBulkRemoveLabel={(label) => {
                      if (onBulkRemoveLabel)
                        onBulkRemoveLabel([...multiSelect.selectedIds], label);
                    }}
                    availableLabels={availableLabels}
                    commonLabels={commonLabels}
                    groups={groupShares.groups}
                    commonGroupIds={commonGroupIds}
                    onBulkToggleGroup={(groupId, share) =>
                      groupShares.bulkToggle(
                        "clipboard",
                        selectedOwnIds,
                        groupId,
                        share,
                      )
                    }
                    onBulkSync={() =>
                      void setCloudCopy(selectedOwnIds, "clipboard", true)
                    }
                    onBulkUnsync={() =>
                      void setCloudCopy(selectedOwnIds, "clipboard", false)
                    }
                  />
                )}
              </div>

              <LabelsButton
                availableLabels={availableLabels}
                entries={entries}
                onAddLabel={onAddLabel}
                onDeleteLabel={onDeleteLabel}
                onRenameLabel={onRenameLabel}
                disabled={multiSelect.isSelecting}
              />
            </JoinedButtons>

            {/* Clear what is neither pinned nor saved */}
            {onClearAll && clearableCount > 0 && (
              <button
                className="cs-tb-btn cs-tb-btn--danger"
                onClick={onClearAll}
                disabled={multiSelect.isSelecting}
                aria-label={`Clear ${clearableCount} unsaved entr${clearableCount === 1 ? "y" : "ies"}`}
                data-tooltip="Clear unsaved"
                data-tooltip-pos="below"
              >
                <TrashIcon size="large" />
                <span className="cs-tb-n">{clearableCount}</span>
              </button>
            )}
          </>
        }
      />

      {/* What the badge cannot say: which filters are on, and what they left. */}
      <ActiveFilterStrip
        names={sf.filterNames}
        matched={sf.filteredEntries.length}
        total={sf.totalCount}
        onClear={sf.clearAllFilters}
      />

      <div
        ref={viewportRef}
        className={`layout-viewport${fading ? " layout-viewport--fading" : ""}`}
      >
        {sf.isFiltering && sf.filteredEntries.length === 0 ? (
          <NoResults sf={sf} />
        ) : (
          <SteadyScroll className="timeline-wrap">
            <div className="timeline-groups">
              {dayGroups.map((group, idx) => (
                <div
                  key={group.key}
                  className={`timeline-group${
                    dayGroups.length === 1
                      ? " timeline-group--only"
                      : idx === dayGroups.length - 1
                        ? " timeline-group--last"
                        : ""
                  }`}
                >
                  {/* Day marker — click to collapse/expand */}
                  <button
                    className={`timeline-day-row${collapsed.has(group.key) ? " timeline-day-row--collapsed" : ""}`}
                    onClick={() => toggleDay(group.key)}
                  >
                    <div className="timeline-day-dot" />
                    <span className="timeline-day-label">{group.label}</span>
                    {group.label !== group.subtitle && (
                      <span className="timeline-day-subtitle">
                        {group.subtitle}
                      </span>
                    )}
                    {collapsed.has(group.key) && (
                      <span className="timeline-day-count">
                        {group.entries.length}
                      </span>
                    )}
                    <ChevronDownIcon
                      className="timeline-day-chevron"
                    />
                  </button>

                  {/* Cards for this day — collapses via grid-template-rows */}
                  <div
                    className={`timeline-group-body${collapsed.has(group.key) ? " timeline-group-body--collapsed" : ""}`}
                  >
                    <div className="timeline-group-body__inner">
                      <VirtualColumns
                        blockKey={group.key}
                        className={
                          layout === "tiles"
                            ? "entry-grid"
                            : layout === "single"
                              ? "entry-single"
                              : "entry-list"
                        }
                        items={group.entries}
                        idOf={entryId}
                        signatureOf={cardSignature}
                        estimate={estimateHeight}
                        columns={columns}
                        store={columnStore}
                        scroller=".layout-viewport"
                        collapsed={collapsed.has(group.key)}
                        renderMoving={(entry) => (
                          <MovingCard
                            entry={entry}
                            imageSize={imageSizes.get(entry.id)}
                          />
                        )}
                        render={(entry) => (
                          <EntryCard
                            entry={entry}
                            imageSize={imageSizes.get(entry.id)}
                            searchQuery={sf.searchQuery}
                            hiddenMatch={secretHits.has(entry.id)}
                            onCopy={onCopy}
                            onDelete={onDelete}
                            onPin={onPin}
                            availableLabels={availableLabels}
                            onSetLabels={onSetLabels}
                            onAddLabel={onAddLabel}
                            isSelecting={multiSelect.isSelecting}
                            isSelected={multiSelect.selectedIds.has(entry.id)}
                            onToggleSelect={multiSelect.toggleSelect}
                            onRangeSelect={handleRangeSelect}
                            onView={openViewer}
                            clickAction={clickAction}
                            isInClipboard={activeClipboardIds.includes(entry.id)}
                            syncState={
                              syncBadgesVisible
                                ? entrySyncStates[`clipboard:${entry.id}`]
                                : undefined
                            }
                            groups={groupShares.groups}
                            signedIn={groupShares.signedIn}
                            itemGroupIds={
                              groupShares.shares[`clipboard:${entry.id}`]
                            }
                            sharedGroupNames={groupShares.namesFor(
                              "clipboard",
                              entry.id,
                            )}
                            waitingGroupNames={groupShares.waitingNamesFor(
                              "clipboard",
                              entry.id,
                            )}
                            owner={entryOwners[`clipboard:${entry.id}`]}
                            onToggleGroup={
                              remoteKeys.has(`clipboard:${entry.id}`)
                                ? undefined
                                : toggleEntryGroup
                            }
                            inCloud={isInCloud(entrySyncStates[`clipboard:${entry.id}`])}
                            onToggleCloud={
                              remoteKeys.has(`clipboard:${entry.id}`)
                                ? undefined
                                : toggleEntryCloud
                            }
                          />
                        )}
                      />
                    </div>
                  </div>
                </div>
              ))}
              <div className="timeline-end">
                <span className="timeline-end-text">
                  You're all caught up
                </span>
              </div>
            </div>
          </SteadyScroll>
        )}
        <BackToTop box={viewportRef} />
      </div>
      <StatusPill
        entries={sf.filteredEntries}
        total={sf.totalCount}
        filtered={sf.isFiltering}
      />
    </div>
  );
};

export default ClipboardScreen;
