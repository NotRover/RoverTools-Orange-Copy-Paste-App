import { isInCloud } from "../../../../hooks/useEntrySyncStates";
import React, { useCallback, useMemo, useRef, useState } from "react";
import type { Note, Group } from "../../../../types";
import { useSticky, useStickySet } from "../../../../hooks/useSticky";
import { FilterIcon } from "../../../icons";
import { PinIcon as PinIconElement } from "../../../entry-types/EntryTypePill";
import {
  CardDivider,
  ChipRow,
  CloudSection,
  DateSection,
  FilterCardShell,
  FilterChip,
  LabelChips,
  OwnerChips,
  SectionLabel,
  dateWindow,
} from "../../clipboard-screen/search-filter/FilterParts";
import type {
  CloudFilter,
  CountMap,
  DatePreset,
  OwnerFilter,
  ShareFilter,
} from "../../clipboard-screen/search-filter/FilterParts";
import { stripHtml } from "../notes-utils";
import "../../clipboard-screen/search-filter/SearchFilter.css";

/* Notes filter.
 *
 * Notes upload, sync and share to groups exactly like clipboard entries - the
 * note card already draws those badges - so they get the same sections. Type
 * is the only one that does not apply: a note has one. */

/** Cloud/group context, same shape the clipboard screen builds. Keys here are
 *  `"note:{id}"`. */
interface NotesCloudContext {
  syncStates: Record<string, unknown>;
  shares: Record<string, string[]>;
  remoteKeys: Set<string>;
  groups: Group[];
  signedIn: boolean;
}

/** Every key a notes filter is stored under, so a caller resetting them cannot
 *  fall behind a filter added later. Mirrors the clipboard screen's list. */
const NOTES_FILTER_KEYS = [
  "ns-f-search",
  "ns-f-pinned",
  "ns-f-labels",
  "ns-f-cloud",
  "ns-f-share",
  "ns-f-groups",
  "ns-f-owner",
  "ns-f-date",
  "ns-f-date-after",
  "ns-f-date-before",
] as const;

/** Point the notes screen at a cloud slice, for a caller about to navigate
 *  there. The clipboard screen's `showOnlyKinds` twin: it writes the storage the
 *  filters mount from (the screen is not mounted yet), clearing everything else
 *  first so a stale filter cannot narrow the slice the user just clicked. */
export function showOnlyNotesCloud(
  opts: { cloud?: CloudFilter; owner?: OwnerFilter } = {},
): void {
  try {
    for (const key of NOTES_FILTER_KEYS) localStorage.removeItem(key);
    if (opts.cloud && opts.cloud !== "any") {
      localStorage.setItem("ns-f-cloud", JSON.stringify(opts.cloud));
    }
    if (opts.owner && opts.owner !== "any") {
      localStorage.setItem("ns-f-owner", JSON.stringify(opts.owner));
    }
  } catch {
    /* Storage blocked: the screen opens unfiltered, which is not wrong. */
  }
}

type Dimension =
  "pinned" | "cloud" | "share" | "groups" | "labels" | "owner" | "date";

interface NotesFilterState {
  pinnedOnly: boolean;
  setPinnedOnly: React.Dispatch<React.SetStateAction<boolean>>;
  selectedLabels: Set<string>;
  toggleLabel: (g: string) => void;
  cloudFilter: CloudFilter;
  setCloudFilter: React.Dispatch<React.SetStateAction<CloudFilter>>;
  shareFilter: ShareFilter;
  setShareFilter: React.Dispatch<React.SetStateAction<ShareFilter>>;
  selectedGroupIds: Set<string>;
  toggleGroupFilter: (id: string) => void;
  ownerFilter: OwnerFilter;
  setOwnerFilter: React.Dispatch<React.SetStateAction<OwnerFilter>>;
  datePreset: DatePreset;
  setDatePreset: (p: DatePreset) => void;
  dateAfter: string;
  setDateAfter: (v: string) => void;
  dateBefore: string;
  setDateBefore: (v: string) => void;
  cloud: NotesCloudContext | null;
  sectionCounts: { quick: number; cloud: number; labels: number; date: number };
  activeFilterCount: number;
  optionCounts: {
    labels: CountMap;
    groups: CountMap;
    pinned: number;
    mine: number;
    others: number;
    inCloud: number;
    localOnly: number;
    shared: number;
    notShared: number;
  };
  filterNames: string[];
  clearAll: () => void;
  filteredNotes: Note[];
  totalCount: number;
  isFiltering: boolean;
  filtersOpen: boolean;
  setFiltersOpen: React.Dispatch<React.SetStateAction<boolean>>;
  filterRef: React.RefObject<HTMLDivElement | null>;
}

export function useNotesFilter(
  notes: Note[],
  search: string,
  cloud: NotesCloudContext | null = null,
): NotesFilterState {
  // Sticky for the same reason as the clipboard filters, and with the same
  // exception: the dropdown itself does not reopen on a return visit.
  const [pinnedOnly, setPinnedOnly] = useSticky("ns-f-pinned", false);
  const [selectedLabels, setSelectedLabels] = useStickySet("ns-f-labels");
  const [cloudFilter, setCloudFilter] = useSticky<CloudFilter>(
    "ns-f-cloud",
    "any",
  );
  const [shareFilter, setShareFilter] = useSticky<ShareFilter>(
    "ns-f-share",
    "any",
  );
  const [selectedGroupIds, setSelectedGroupIds] = useStickySet("ns-f-groups");
  const [ownerFilter, setOwnerFilter] = useSticky<OwnerFilter>(
    "ns-f-owner",
    "any",
  );
  const [datePreset, setDatePreset] = useSticky<DatePreset>("ns-f-date", "any");
  const [dateAfter, setDateAfter] = useSticky("ns-f-date-after", "");
  const [dateBefore, setDateBefore] = useSticky("ns-f-date-before", "");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filterRef = useRef<HTMLDivElement>(null);

  const toggleLabel = useCallback((g: string) => {
    setSelectedLabels((prev) => {
      const next = new Set(prev);
      if (next.has(g)) next.delete(g);
      else next.add(g);
      return next;
    });
  }, []);

  const toggleGroupFilter = useCallback((id: string) => {
    setSelectedGroupIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const sectionCounts = useMemo(
    () => ({
      quick:
        (pinnedOnly ? 1 : 0) +
        (cloud?.signedIn && ownerFilter !== "any" ? 1 : 0),
      cloud: cloud?.signedIn
        ? (cloudFilter !== "any" ? 1 : 0) +
          (shareFilter !== "any" ? 1 : 0) +
          selectedGroupIds.size
        : 0,
      labels: selectedLabels.size,
      date: datePreset === "any" ? 0 : 1,
    }),
    [
      pinnedOnly,
      ownerFilter,
      cloud?.signedIn,
      cloudFilter,
      shareFilter,
      selectedGroupIds,
      selectedLabels,
      datePreset,
    ],
  );

  const activeFilterCount = useMemo(
    () => Object.values(sectionCounts).reduce((a, b) => a + b, 0),
    [sectionCounts],
  );

  const clearAll = useCallback(() => {
    setPinnedOnly(false);
    setSelectedLabels(new Set());
    setCloudFilter("any");
    setShareFilter("any");
    setSelectedGroupIds(new Set());
    setOwnerFilter("any");
    setDatePreset("any");
    setDateAfter("");
    setDateBefore("");
  }, []);

  const passes = useCallback(
    (n: Note, skip: Dimension | null): boolean => {
      if (skip !== "pinned" && pinnedOnly && !n.pinned) return false;
      if (skip !== "labels" && selectedLabels.size > 0) {
        if (!n.labels.some((g) => selectedLabels.has(g))) return false;
      }
      if (skip !== "date") {
        const [from, to] = dateWindow(datePreset, dateAfter, dateBefore);
        if (n.updated_at < from || n.updated_at > to) return false;
      }
      // Signed out none of it applies, the clipboard screen's rule (see
      // `CloudFilterContext.signedIn` in SearchFilter.tsx).
      if (cloud?.signedIn) {
        const key = `note:${n.id}`;
        if (skip !== "cloud" && cloudFilter !== "any") {
          if (isInCloud(cloud.syncStates[key]) !== (cloudFilter === "in")) return false;
        }
        if (skip !== "share" && shareFilter !== "any") {
          const shared = (cloud.shares[key]?.length ?? 0) > 0;
          if (shared !== (shareFilter === "shared")) return false;
        }
        if (skip !== "groups" && selectedGroupIds.size > 0) {
          const ids = cloud.shares[key] ?? [];
          if (!ids.some((id) => selectedGroupIds.has(id))) return false;
        }
        if (skip !== "owner" && ownerFilter !== "any") {
          // A key in `remoteKeys` arrived from someone else, so "mine" is its
          // absence rather than a field on the note.
          const mine = !cloud.remoteKeys.has(key);
          if (mine !== (ownerFilter === "mine")) return false;
        }
      }
      const q = search.trim().toLowerCase();
      if (q) {
        const hit =
          n.title.toLowerCase().includes(q) ||
          stripHtml(n.content).toLowerCase().includes(q) ||
          n.labels.some((g) => g.toLowerCase().includes(q));
        if (!hit) return false;
      }
      return true;
    },
    [
      pinnedOnly,
      selectedLabels,
      datePreset,
      dateAfter,
      dateBefore,
      cloud,
      cloudFilter,
      shareFilter,
      selectedGroupIds,
      ownerFilter,
      search,
    ],
  );

  const filteredNotes = useMemo(
    () => notes.filter((n) => passes(n, null)),
    [notes, passes],
  );

  const optionCounts = useMemo(() => {
    const pool = (skip: Dimension) => notes.filter((n) => passes(n, skip));
    const key = (n: Note) => `note:${n.id}`;
    const tally = (
      items: Note[],
      keys: string[],
      of: (n: Note) => string[],
    ) => {
      const out: CountMap = {};
      for (const k of keys) out[k] = 0;
      for (const n of items) {
        for (const k of of(n)) if (k in out) out[k] += 1;
      }
      return out;
    };

    const labelNames = Array.from(new Set(notes.flatMap((n) => n.labels)));
    const groupIds = (cloud?.groups ?? []).map((s) => s.id);
    const cloudPool = cloud ? pool("cloud") : [];
    const sharePool = cloud ? pool("share") : [];

    return {
      labels: tally(pool("labels"), labelNames, (n) => n.labels),
      groups: tally(pool("groups"), groupIds, (n) =>
        cloud ? (cloud.shares[key(n)] ?? []) : [],
      ),
      pinned: pool("pinned").filter((n) => n.pinned).length,
      mine: cloud
        ? pool("owner").filter((n) => !cloud.remoteKeys.has(key(n))).length
        : 0,
      others: cloud
        ? pool("owner").filter((n) => cloud.remoteKeys.has(key(n))).length
        : 0,
      inCloud: cloudPool.filter((n) => isInCloud(cloud?.syncStates[key(n)])).length,
      localOnly: cloudPool.filter((n) => !isInCloud(cloud?.syncStates[key(n)])).length,
      shared: sharePool.filter((n) => (cloud?.shares[key(n)]?.length ?? 0) > 0)
        .length,
      notShared: sharePool.filter(
        (n) => (cloud?.shares[key(n)]?.length ?? 0) === 0,
      ).length,
    };
  }, [notes, passes, cloud]);

  const filterNames = useMemo(() => {
    const out: string[] = [];
    if (pinnedOnly) out.push("Pinned");
    if (cloud?.signedIn) {
      if (ownerFilter === "mine") out.push("Mine");
      else if (ownerFilter === "others") out.push("From others");
      if (cloudFilter !== "any") {
        out.push(cloudFilter === "in" ? "In cloud" : "Local only");
      }
      if (shareFilter !== "any") {
        out.push(shareFilter === "shared" ? "In a group" : "Not shared");
      }
      for (const s of cloud.groups) {
        if (selectedGroupIds.has(s.id)) out.push(s.name);
      }
    }
    selectedLabels.forEach((g) => out.push(g));
    if (datePreset === "today") out.push("Today");
    if (datePreset === "7d") out.push("Last 7 days");
    if (datePreset === "range") out.push("Date range");
    return out;
  }, [
    pinnedOnly,
    ownerFilter,
    cloud,
    cloudFilter,
    shareFilter,
    selectedGroupIds,
    selectedLabels,
    datePreset,
  ]);

  return {
    pinnedOnly,
    setPinnedOnly,
    selectedLabels,
    toggleLabel,
    cloudFilter,
    setCloudFilter,
    shareFilter,
    setShareFilter,
    selectedGroupIds,
    toggleGroupFilter,
    ownerFilter,
    setOwnerFilter,
    datePreset,
    setDatePreset,
    dateAfter,
    setDateAfter,
    dateBefore,
    setDateBefore,
    cloud,
    sectionCounts,
    activeFilterCount,
    optionCounts,
    filterNames,
    clearAll,
    filteredNotes,
    totalCount: notes.length,
    isFiltering: search.trim().length > 0 || activeFilterCount > 0,
    filtersOpen,
    setFiltersOpen,
    filterRef,
  };
}

// ── Notes Filter Dropdown Component ──────────────────────────────────

interface NotesFilterDropdownProps {
  nf: NotesFilterState;
  availableLabels: string[];
}

const NotesFilterDropdown: React.FC<NotesFilterDropdownProps> = ({
  nf,
  availableLabels,
}) => {
  const dateSection = (
    <DateSection
      preset={nf.datePreset}
      setPreset={nf.setDatePreset}
      after={nf.dateAfter}
      setAfter={nf.setDateAfter}
      before={nf.dateBefore}
      setBefore={nf.setDateBefore}
    />
  );

  return (
    <div className="sort-dropdown" ref={nf.filterRef}>
      <button
        className={`cs-tb-btn${nf.filtersOpen ? " cs-tb-btn--open" : ""}`}
        onClick={() => {
          if (!nf.filtersOpen)
            document.dispatchEvent(new Event("tooltip:hide"));
          nf.setFiltersOpen((v) => !v);
        }}
        data-tooltip="Filters"
        data-tooltip-pos="below"
      >
        <FilterIcon size={12} />
        {nf.activeFilterCount > 0 && (
          <span className="cs-tb-badge">{nf.activeFilterCount}</span>
        )}
      </button>
      {nf.filtersOpen && (
        <FilterCardShell
          matched={nf.filteredNotes.length}
          total={nf.totalCount}
          activeCount={nf.activeFilterCount}
          onClear={nf.clearAll}
          compact
          /* Cloud is the tall section, so it takes the second column on its own
           with the short date row under it; the labels chips balance it in
           the first. Signed out there is no cloud, so it stays one column. */
          secondary={
            nf.cloud?.signedIn ? (
              <>
                <CloudSection
                  groups={nf.cloud.groups}
                  cloudFilter={nf.cloudFilter}
                  setCloudFilter={nf.setCloudFilter}
                  shareFilter={nf.shareFilter}
                  setShareFilter={nf.setShareFilter}
                  selectedGroupIds={nf.selectedGroupIds}
                  toggleGroup={nf.toggleGroupFilter}
                  count={nf.sectionCounts.cloud}
                  counts={{
                    inCloud: nf.optionCounts.inCloud,
                    localOnly: nf.optionCounts.localOnly,
                    shared: nf.optionCounts.shared,
                    notShared: nf.optionCounts.notShared,
                    groups: nf.optionCounts.groups,
                  }}
                />

                <CardDivider />
                {dateSection}
              </>
            ) : undefined
          }
        >
          <div className="cs-card-section">
            <SectionLabel name="Quick" count={nf.sectionCounts.quick} />
            <ChipRow>
              <FilterChip
                label="Pinned"
                on={nf.pinnedOnly}
                onToggle={() => nf.setPinnedOnly((v) => !v)}
                count={nf.optionCounts.pinned}
                icon={PinIconElement}
              />
              {nf.cloud?.signedIn && (
                <OwnerChips
                  value={nf.ownerFilter}
                  set={nf.setOwnerFilter}
                  counts={{
                    mine: nf.optionCounts.mine,
                    others: nf.optionCounts.others,
                  }}
                />
              )}
            </ChipRow>
          </div>

          {availableLabels.length > 0 && (
            <>
              <CardDivider />
              <div className="cs-card-section">
                <SectionLabel
                  name="Labels"
                  count={nf.sectionCounts.labels}
                  hint="any label"
                />
                <LabelChips
                  labels={availableLabels}
                  selected={nf.selectedLabels}
                  onToggle={nf.toggleLabel}
                  counts={nf.optionCounts.labels}
                />
              </div>
            </>
          )}

          {/* One column: date has nowhere else to go. */}
          {!nf.cloud?.signedIn && (
            <>
              <CardDivider />
              {dateSection}
            </>
          )}
        </FilterCardShell>
      )}
    </div>
  );
};

export default NotesFilterDropdown;
