import { isInCloud } from "../../../../hooks/useEntrySyncStates";
import React, { useCallback, useMemo, useRef, useState } from "react";
import type { ClipboardEntry, DisplayKind, Group } from "../../../../types";
import { useSticky, useStickySet } from "../../../../hooks/useSticky";
import {
  deriveDisplayKind,
  htmlPlainText,
  imageDisplayName,
} from "../../../../types";
import {
  TYPE_LABELS,
  PinIcon as PinIconElement,
} from "../../../entry-types/EntryTypePill";
import { FilterIcon, SearchXIcon, SaveStarIcon, KeyIcon } from "../../../icons";
import { SECRET_LABEL, secretTitle } from "../../../entry-types/SecretContent";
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
  TypeGrid,
  dateWindow,
} from "./FilterParts";
import type {
  CloudFilter,
  CountMap,
  DatePreset,
  OwnerFilter,
  ShareFilter,
} from "./FilterParts";
import "./SearchFilter.css";

const ALL_DISPLAY_KINDS: DisplayKind[] = [
  "text",
  "url",
  "html",
  "image",
  "video",
  "document",
  "file",
  "folder",
];

/** The label that backs the Saved quick filter. Shown alongside Pinned rather
 *  than in the label list, because it is a system tag, not one you made. */
const SAVED_LABEL = "Saved";
const NO_HITS: ReadonlySet<string> = new Set();

function entryText(entry: ClipboardEntry): string {
  // A secret's text is not here: its name is matched here, its hidden text by
  // Rust (`CloudFilterContext.secretHits`).
  if (entry.secret) return secretTitle(entry);
  if (entry.type === "html") return htmlPlainText(entry.content);
  if (entry.type === "image") return imageDisplayName(entry);
  return entry.content;
}

/** Case-insensitive matcher for one query, compiled once and reused.
 *
 *  The obvious `text.toLowerCase().includes(q)` allocates a full-length
 *  lowercased copy of every entry's content, and the predicate below runs over
 *  the whole history on each keystroke - then again per dimension for the
 *  option counts. A case-insensitive regexp scans the string in place instead,
 *  so a long entry costs no allocation at all. */
let matcherFor = "";
let matcher = /(?:)/;

function queryMatcher(q: string): RegExp {
  if (q !== matcherFor) {
    matcherFor = q;
    matcher = new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "i");
  }
  return matcher;
}

/** Matches content and label names, so a word that is a filter in one place
 *  is not invisible in the other. A secret also matches on its hidden text,
 *  which only Rust can check. */
function matchesQuery(entry: ClipboardEntry, q: string, secretHits: ReadonlySet<string>): boolean {
  const re = queryMatcher(q);
  if (re.test(entryText(entry))) return true;
  if (entry.secret && secretHits.has(entry.id)) return true;
  return (entry.labels ?? []).some((g) => re.test(g));
}

// Hook

/** Cloud/group context the filters read. Supplied by the screen, which already
 *  holds these for the cards, so the hook stays free of Tauri calls. */
interface CloudFilterContext {
  /** Entry keys (`"clipboard:{id}"`) with a copy on the server. */
  syncStates: Record<string, unknown>;
  /** Group ids per entry key. */
  shares: Record<string, string[]>;
  /** Entry keys another member wrote. */
  remoteKeys: Set<string>;
  /** Groups this account belongs to, for the per-group rows. */
  groups: Group[];
  /** False when no account is signed in, which hides the whole section and
   *  the owner chips. Their saved choices then sit out of the list, the badge
   *  and the names, and apply again on sign-in. A session still restoring
   *  reads as signed out, so the list can briefly show more, never less. */
  signedIn: boolean;
  /** Secrets whose hidden text matches the current search, from
   *  `useSecretMatches`. Ids only: the text never reaches the UI. */
  secretHits: ReadonlySet<string>;
}

/** Selections per section. The card's badge is their sum, so a section and the
 *  badge can never disagree. */
interface SectionCounts {
  quick: number;
  kinds: number;
  cloud: number;
  labels: number;
  date: number;
}

/** What each option would leave you with: every other filter applied, that
 *  option's own dimension excluded. */
interface OptionCounts {
  kinds: CountMap;
  labels: CountMap;
  groups: CountMap;
  pinned: number;
  saved: number;
  secret: number;
  mine: number;
  others: number;
  inCloud: number;
  localOnly: number;
  shared: number;
  notShared: number;
}

/** Which dimension to leave out of a pass, when counting that dimension. */
type Dimension =
  | "pinned"
  | "saved"
  | "secret"
  | "kinds"
  | "cloud"
  | "share"
  | "groups"
  | "labels"
  | "owner"
  | "date";

interface SearchFilterState {
  searchQuery: string;
  setSearchQuery: (q: string) => void;
  selectedKinds: Set<DisplayKind>;
  toggleKind: (k: DisplayKind) => void;
  pinnedOnly: boolean;
  setPinnedOnly: React.Dispatch<React.SetStateAction<boolean>>;
  datePreset: DatePreset;
  setDatePreset: (p: DatePreset) => void;
  dateAfter: string;
  setDateAfter: (v: string) => void;
  dateBefore: string;
  setDateBefore: (v: string) => void;
  filtersOpen: boolean;
  setFiltersOpen: React.Dispatch<React.SetStateAction<boolean>>;
  selectedFilterLabels: Set<string>;
  toggleFilterLabel: (g: string) => void;
  cloudFilter: CloudFilter;
  setCloudFilter: React.Dispatch<React.SetStateAction<CloudFilter>>;
  shareFilter: ShareFilter;
  setShareFilter: React.Dispatch<React.SetStateAction<ShareFilter>>;
  selectedGroupIds: Set<string>;
  toggleGroupFilter: (id: string) => void;
  ownerFilter: OwnerFilter;
  setOwnerFilter: React.Dispatch<React.SetStateAction<OwnerFilter>>;
  cloud: CloudFilterContext | null;
  sectionCounts: SectionCounts;
  activeFilterCount: number;
  optionCounts: OptionCounts;
  /** Active filters in plain words, for the strip and the empty state. */
  filterNames: string[];
  clearAllFilters: () => void;
  filteredEntries: ClipboardEntry[];
  totalCount: number;
  isFiltering: boolean;
  filterRef: React.RefObject<HTMLDivElement | null>;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
}

/** Every key a clipboard filter is stored under, listed next to the hooks that
 *  own them so a reset cannot fall behind a filter added later. */
const FILTER_KEYS = [
  "sc-f-search",
  "sc-f-cloud",
  "sc-f-share",
  "sc-f-groups",
  "sc-f-received",
  "sc-f-owner",
  "sc-f-kinds",
  "sc-f-pinned",
  "sc-f-date",
  "sc-f-date-after",
  "sc-f-date-before",
  "sc-f-labels",
] as const;

/** Point the clipboard screen at one set of kinds, for a caller that is about
 *  to navigate there.
 *
 *  Writes the storage the filters mount from rather than any live state: one
 *  screen is mounted at a time, so the clipboard screen does not exist yet and
 *  will read these on its way in. Everything else is cleared first - arriving
 *  with a stale date range still on would show a filtered slice of the thing
 *  the user just clicked a count of. */
export function showOnlyKinds(
  kinds: DisplayKind[],
  opts: { cloud?: CloudFilter; owner?: OwnerFilter } = {},
): void {
  try {
    for (const key of FILTER_KEYS) localStorage.removeItem(key);
    localStorage.setItem("sc-f-kinds", JSON.stringify(kinds));
    // A caller counting what is on the server wants the screen narrowed to
    // that, not to every local entry of the same kind.
    if (opts.cloud && opts.cloud !== "any") {
      localStorage.setItem("sc-f-cloud", JSON.stringify(opts.cloud));
    }
    // The cloud tally is "only what you uploaded", so a row opened from it must
    // land on the same slice - mine, not everything of that kind that also
    // includes items others shared into the account.
    if (opts.owner && opts.owner !== "any") {
      localStorage.setItem("sc-f-owner", JSON.stringify(opts.owner));
    }
  } catch {
    /* Storage blocked: the screen opens unfiltered, which is not wrong. */
  }
}

export function useSearchFilter(
  entries: ClipboardEntry[],
  cloud: CloudFilterContext | null = null,
): SearchFilterState {
  // Every applied filter is sticky: the screen unmounts on a switch, and a
  // narrowed list silently going back to everything is worse than remembering
  // it - the chip row and Clear filters both say what is on. The dropdown
  // being open is not, since reopening itself on a return visit is not a
  // preference anyone expressed.
  const [searchQuery, setSearchQuery] = useSticky("sc-f-search", "");
  const [cloudFilter, setCloudFilter] = useSticky<CloudFilter>(
    "sc-f-cloud",
    "any",
  );
  const [shareFilter, setShareFilter] = useSticky<ShareFilter>(
    "sc-f-share",
    "any",
  );
  const [selectedGroupIds, setSelectedGroupIds] = useStickySet("sc-f-groups");
  const [ownerFilter, setOwnerFilter] = useSticky<OwnerFilter>(
    "sc-f-owner",
    "any",
  );
  const [selectedKinds, setSelectedKinds] = useStickySet<DisplayKind>(
    "sc-f-kinds",
  );
  const [pinnedOnly, setPinnedOnly] = useSticky("sc-f-pinned", false);
  const [datePreset, setDatePreset] = useSticky<DatePreset>("sc-f-date", "any");
  const [dateAfter, setDateAfter] = useSticky("sc-f-date-after", "");
  const [dateBefore, setDateBefore] = useSticky("sc-f-date-before", "");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [selectedFilterLabels, setSelectedFilterLabels] =
    useStickySet("sc-f-labels");
  const filterRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const toggleKind = useCallback((k: DisplayKind) => {
    setSelectedKinds((prev) => {
      const next = new Set(prev);
      if (next.has(k)) next.delete(k);
      else next.add(k);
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

  const toggleFilterLabel = useCallback((g: string) => {
    setSelectedFilterLabels((prev) => {
      const next = new Set(prev);
      if (next.has(g)) next.delete(g);
      else next.add(g);
      return next;
    });
  }, []);

  const savedOnly = selectedFilterLabels.has(SAVED_LABEL);
  const secretOnly = selectedFilterLabels.has(SECRET_LABEL);

  /** Labels you made, without the system tag the Saved switch owns. */
  const userLabels = useMemo(() => {
    const next = new Set(selectedFilterLabels);
    next.delete(SAVED_LABEL);
    next.delete(SECRET_LABEL);
    return next;
  }, [selectedFilterLabels]);

  const sectionCounts = useMemo<SectionCounts>(
    () => ({
      quick:
        (pinnedOnly ? 1 : 0) +
        (savedOnly ? 1 : 0) +
        (secretOnly ? 1 : 0) +
        (cloud?.signedIn && ownerFilter !== "any" ? 1 : 0),
      kinds: selectedKinds.size,
      cloud: cloud?.signedIn
        ? (cloudFilter !== "any" ? 1 : 0) +
          (shareFilter !== "any" ? 1 : 0) +
          selectedGroupIds.size
        : 0,
      labels: userLabels.size,
      date: datePreset === "any" ? 0 : 1,
    }),
    [
      pinnedOnly,
      savedOnly,
      secretOnly,
      ownerFilter,
      selectedKinds,
      cloud?.signedIn,
      cloudFilter,
      shareFilter,
      selectedGroupIds,
      userLabels,
      datePreset,
    ],
  );

  const activeFilterCount = useMemo(
    () => Object.values(sectionCounts).reduce((a, b) => a + b, 0),
    [sectionCounts],
  );

  const clearAllFilters = useCallback(() => {
    setSelectedKinds(new Set());
    setPinnedOnly(false);
    setDatePreset("any");
    setDateAfter("");
    setDateBefore("");
    setSelectedFilterLabels(new Set());
    setCloudFilter("any");
    setShareFilter("any");
    setSelectedGroupIds(new Set());
    setOwnerFilter("any");
  }, []);

  /** One predicate for the list and for every count. `skip` leaves a single
   *  dimension out, so a count reads as "what I get if I pick this" rather
   *  than "what is showing now". */
  const passes = useCallback(
    (e: ClipboardEntry, skip: Dimension | null): boolean => {
      if (skip !== "pinned" && pinnedOnly && !e.pinned) return false;
      if (skip !== "saved" && savedOnly && !e.labels?.includes(SAVED_LABEL))
        return false;
      if (skip !== "secret" && secretOnly && !e.labels?.includes(SECRET_LABEL))
        return false;
      if (skip !== "kinds" && selectedKinds.size > 0) {
        if (!selectedKinds.has(deriveDisplayKind(e))) return false;
      }
      if (skip !== "labels" && userLabels.size > 0) {
        if (!e.labels?.some((g) => userLabels.has(g))) return false;
      }
      if (skip !== "date") {
        const [from, to] = dateWindow(datePreset, dateAfter, dateBefore);
        if (e.timestamp < from || e.timestamp > to) return false;
      }
      // Cloud and group state is Rust-owned bookkeeping keyed by entry id,
      // not fields on the entry, so it all resolves through the same key.
      // Signed out none of it applies; see `CloudFilterContext.signedIn`.
      if (cloud?.signedIn) {
        const key = `clipboard:${e.id}`;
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
          // Present in `remoteKeys` means it arrived from someone else, so
          // "mine" is its absence rather than a fact recorded on the entry.
          const mine = !cloud.remoteKeys.has(key);
          if (mine !== (ownerFilter === "mine")) return false;
        }
      }
      if (searchQuery.trim() && !matchesQuery(e, searchQuery.trim(), cloud?.secretHits ?? NO_HITS))
        return false;
      return true;
    },
    [
      pinnedOnly,
      savedOnly,
      secretOnly,
      selectedKinds,
      userLabels,
      datePreset,
      dateAfter,
      dateBefore,
      cloud,
      cloudFilter,
      shareFilter,
      selectedGroupIds,
      ownerFilter,
      searchQuery,
    ],
  );

  const filteredEntries = useMemo(
    () => entries.filter((e) => passes(e, null)),
    [entries, passes],
  );

  const optionCounts = useMemo<OptionCounts>(() => {
    const pool = (skip: Dimension) => entries.filter((e) => passes(e, skip));
    const tally = <T extends string>(
      items: ClipboardEntry[],
      keys: T[],
      of: (e: ClipboardEntry) => T[] | T,
    ): CountMap => {
      const out: CountMap = {};
      for (const k of keys) out[k] = 0;
      for (const e of items) {
        const v = of(e);
        for (const k of Array.isArray(v) ? v : [v]) {
          if (k in out) out[k] += 1;
        }
      }
      return out;
    };

    const key = (e: ClipboardEntry) => `clipboard:${e.id}`;
    const groupIds = (cloud?.groups ?? []).map((s) => s.id);
    const labelNames = Array.from(
      new Set(entries.flatMap((e) => e.labels ?? [])),
    ).filter((g) => g !== SAVED_LABEL && g !== SECRET_LABEL);

    const cloudPool = cloud ? pool("cloud") : [];
    const sharePool = cloud ? pool("share") : [];

    return {
      kinds: tally(pool("kinds"), ALL_DISPLAY_KINDS, deriveDisplayKind),
      labels: tally(pool("labels"), labelNames, (e) => e.labels ?? []),
      groups: tally(pool("groups"), groupIds, (e) =>
        cloud ? (cloud.shares[key(e)] ?? []) : [],
      ),
      pinned: pool("pinned").filter((e) => e.pinned).length,
      saved: pool("saved").filter((e) => e.labels?.includes(SAVED_LABEL))
        .length,
      secret: pool("secret").filter((e) => e.labels?.includes(SECRET_LABEL))
        .length,
      mine: cloud
        ? pool("owner").filter((e) => !cloud.remoteKeys.has(key(e))).length
        : 0,
      others: cloud
        ? pool("owner").filter((e) => cloud.remoteKeys.has(key(e))).length
        : 0,
      inCloud: cloudPool.filter((e) => isInCloud(cloud?.syncStates[key(e)])).length,
      localOnly: cloudPool.filter((e) => !isInCloud(cloud?.syncStates[key(e)])).length,
      shared: sharePool.filter(
        (e) => (cloud?.shares[key(e)]?.length ?? 0) > 0,
      ).length,
      notShared: sharePool.filter(
        (e) => (cloud?.shares[key(e)]?.length ?? 0) === 0,
      ).length,
    };
  }, [entries, passes, cloud]);

  const filterNames = useMemo(() => {
    const out: string[] = [];
    if (pinnedOnly) out.push("Pinned");
    if (savedOnly) out.push("Saved");
    if (secretOnly) out.push("Secrets");
    if (cloud?.signedIn) {
      if (ownerFilter === "mine") out.push("Mine");
      else if (ownerFilter === "others") out.push("From others");
    }
    for (const k of ALL_DISPLAY_KINDS) {
      if (selectedKinds.has(k)) out.push(TYPE_LABELS[k]);
    }
    if (cloud?.signedIn) {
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
    userLabels.forEach((g) => out.push(g));
    if (datePreset === "today") out.push("Today");
    if (datePreset === "7d") out.push("Last 7 days");
    if (datePreset === "range") out.push("Date range");
    return out;
  }, [
    pinnedOnly,
    savedOnly,
    secretOnly,
    ownerFilter,
    selectedKinds,
    cloud,
    cloudFilter,
    shareFilter,
    selectedGroupIds,
    userLabels,
    datePreset,
  ]);

  const isFiltering = searchQuery.trim().length > 0 || activeFilterCount > 0;

  return {
    searchQuery,
    setSearchQuery,
    selectedKinds,
    toggleKind,
    pinnedOnly,
    setPinnedOnly,
    datePreset,
    setDatePreset,
    dateAfter,
    setDateAfter,
    dateBefore,
    setDateBefore,
    filtersOpen,
    setFiltersOpen,
    selectedFilterLabels,
    toggleFilterLabel,
    cloudFilter,
    setCloudFilter,
    shareFilter,
    setShareFilter,
    selectedGroupIds,
    toggleGroupFilter,
    ownerFilter,
    setOwnerFilter,
    cloud,
    sectionCounts,
    activeFilterCount,
    optionCounts,
    filterNames,
    clearAllFilters,
    filteredEntries,
    totalCount: entries.length,
    isFiltering,
    filterRef,
    searchInputRef,
  };
}

// Filter dropdown component

interface FilterDropdownProps {
  sf: SearchFilterState;
  availableLabels: string[];
}

export const FilterDropdown: React.FC<FilterDropdownProps> = ({
  sf,
  availableLabels,
}) => {
  const labels = availableLabels.filter(
    (g) => g !== SAVED_LABEL && g !== SECRET_LABEL,
  );

  const dateSection = (
    <DateSection
      preset={sf.datePreset}
      setPreset={sf.setDatePreset}
      after={sf.dateAfter}
      setAfter={sf.setDateAfter}
      before={sf.dateBefore}
      setBefore={sf.setDateBefore}
    />
  );

  const labelsSection = labels.length > 0 && (
    <div className="cs-card-section">
      <SectionLabel
        name="Labels"
        count={sf.sectionCounts.labels}
        hint="any label"
      />
      <LabelChips
        labels={labels}
        selected={sf.selectedFilterLabels}
        onToggle={sf.toggleFilterLabel}
        counts={sf.optionCounts.labels}
      />
    </div>
  );

  /* Only worth a second column when there is enough to put in it: signed out
     with no labels, the card has nothing to move over. */
  const splitColumns = !!sf.cloud?.signedIn || labels.length > 0;

  return (
    <div className="sort-dropdown" ref={sf.filterRef}>
      <button
        className={`cs-tb-btn${sf.filtersOpen ? " cs-tb-btn--open" : ""}`}
        onClick={() => {
          if (!sf.filtersOpen) document.dispatchEvent(new Event("tooltip:hide"));
          sf.setFiltersOpen((v) => !v);
        }}
        data-tooltip="Filters"
        data-tooltip-pos="below"
      >
        <FilterIcon size="large" />
        {sf.activeFilterCount > 0 && (
          <span className="cs-tb-badge">{sf.activeFilterCount}</span>
        )}
      </button>
      {sf.filtersOpen && (
        <FilterCardShell
          matched={sf.filteredEntries.length}
          total={sf.totalCount}
          activeCount={sf.activeFilterCount}
          onClear={sf.clearAllFilters}
          secondary={
            splitColumns ? (
              <>
                {/* Hidden entirely when signed out, where every answer is the
                    same. The column then holds labels and date alone. */}
                {sf.cloud?.signedIn && (
                  <CloudSection
                    groups={sf.cloud.groups}
                    cloudFilter={sf.cloudFilter}
                    setCloudFilter={sf.setCloudFilter}
                    shareFilter={sf.shareFilter}
                    setShareFilter={sf.setShareFilter}
                    selectedGroupIds={sf.selectedGroupIds}
                    toggleGroup={sf.toggleGroupFilter}
                    count={sf.sectionCounts.cloud}
                    counts={{
                      inCloud: sf.optionCounts.inCloud,
                      localOnly: sf.optionCounts.localOnly,
                      shared: sf.optionCounts.shared,
                      notShared: sf.optionCounts.notShared,
                      groups: sf.optionCounts.groups,
                    }}
                  />
                )}

                {labelsSection && (
                  <>
                    <CardDivider />
                    {labelsSection}
                  </>
                )}
              </>
            ) : undefined
          }
        >
          {/* Quick: the one-off switches, which were split across two
              sections at opposite ends of the card. */}
          <div className="cs-card-section">
            <SectionLabel name="Quick" count={sf.sectionCounts.quick} />
            <ChipRow>
              <FilterChip
                label="Pinned"
                on={sf.pinnedOnly}
                onToggle={() => sf.setPinnedOnly((v) => !v)}
                count={sf.optionCounts.pinned}
                icon={PinIconElement}
              />
              <FilterChip
                label="Saved"
                on={sf.selectedFilterLabels.has(SAVED_LABEL)}
                onToggle={() => sf.toggleFilterLabel(SAVED_LABEL)}
                count={sf.optionCounts.saved}
                color={{ bg: "color-mix(in srgb, var(--green) 16%, transparent)", fg: "var(--green)" }}
                icon={<SaveStarIcon filled />}
              />
              <FilterChip
                label="Secrets"
                on={sf.selectedFilterLabels.has(SECRET_LABEL)}
                onToggle={() => sf.toggleFilterLabel(SECRET_LABEL)}
                count={sf.optionCounts.secret}
                color={{ bg: "color-mix(in srgb, var(--secret) 16%, transparent)", fg: "var(--secret)" }}
                icon={<KeyIcon />}
              />
              {sf.cloud?.signedIn && (
                <OwnerChips
                  value={sf.ownerFilter}
                  set={sf.setOwnerFilter}
                  counts={{
                    mine: sf.optionCounts.mine,
                    others: sf.optionCounts.others,
                  }}
                />
              )}
            </ChipRow>
          </div>

          <CardDivider />
          <div className="cs-card-section">
            <SectionLabel
              name="Type"
              count={sf.sectionCounts.kinds}
              hint="all types"
            />
            <TypeGrid
              kinds={ALL_DISPLAY_KINDS}
              selected={sf.selectedKinds}
              onToggle={sf.toggleKind}
              counts={sf.optionCounts.kinds}
            />
          </div>

          <CardDivider />
          {dateSection}
        </FilterCardShell>
      )}
    </div>
  );
};

// No results component

interface NoResultsProps {
  sf: SearchFilterState;
}

export const NoResults: React.FC<NoResultsProps> = ({ sf }) => {
  const names = sf.filterNames.join(", ");
  return (
    <div className="cs-no-results" data-no-highlight>
      <SearchXIcon size="screen" className="cs-no-results-icon" />
      <p className="cs-no-results-title">No results</p>
      <p className="cs-no-results-subtitle">
        {sf.searchQuery.trim() ? (
          <>
            Nothing matches &quot;{sf.searchQuery.trim()}&quot;
            {names ? <> with {names}</> : null}.
          </>
        ) : (
          <>No entries match {names || "the current filters"}.</>
        )}
      </p>
    </div>
  );
};
