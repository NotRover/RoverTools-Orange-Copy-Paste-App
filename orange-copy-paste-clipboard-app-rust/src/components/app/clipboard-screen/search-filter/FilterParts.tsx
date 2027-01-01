import { sharedNow } from "../../../../clock";
import React, { useLayoutEffect, useRef } from "react";
import type { DisplayKind, Group } from "../../../../types";
import { labelColor } from "../../../../types";
import { TYPE_LABELS, TypeIcon } from "../../../entry-types/EntryTypePill";
import {
  CloseIcon,
  FilterIcon,
  ArrowDownIcon,
  ArrowUpIcon,
  CloudDoneIcon,
  CloudOffIcon,
  PeopleIcon,
  PersonIcon,
} from "../../../icons";
import { Button, IconButton } from "../../../../design/Button";
import { Checkbox, Segmented, TextField } from "../../../../design/Fields";
import "../../../../design/floating.css";
import "../../../../design/panel.css";
import "./SearchFilter.css";
import { LabelIcon } from "../../../LabelIcon";
import { GroupAvatar } from "../../groups-screen/GroupAvatar";

/* Shared filter parts.
 *
 * Every screen that filters - clipboard, notes, and a group's send rules -
 * draws the same sections, so they live here rather than three times over.
 * These are dumb renderers on purpose: each screen counts its own items,
 * because the thing being counted differs (entries, notes, or what a rule
 * would catch), and only the numbers are shared shapes. */

/** A count per option value, for the option counts these parts render. */
export const ALL_DISPLAY_KINDS: DisplayKind[] = [
  "text",
  "url",
  "html",
  "image",
  "video",
  "document",
  "file",
  "folder",
];

export type CountMap = Record<string, number>;

/* ── Chip ─────────────────────────────────────────────────────────────
 * One picker shape for quick toggles, groups and labels. Squircle, on the
 * theme's radius scale - a fully round pill reads as a different family
 * from the app's cards and buttons. */

interface FilterChipProps {
  label: string;
  on: boolean;
  onToggle: () => void;
  /** Omit for a chip whose count would be noise rather than help. */
  count?: number;
  icon?: React.ReactNode;
  /** Selected colours. Defaults to the accent. */
  color?: { bg: string; fg: string };
  title?: string;
}

export const FilterChip: React.FC<FilterChipProps> = ({
  label,
  on,
  onToggle,
  count,
  icon,
  color,
  title,
}) => {
  const dead = count === 0 && !on;
  const tint = color ?? {
    bg: "var(--accent-dim-strong)",
    fg: "var(--accent)",
  };
  return (
    <button
      type="button"
      className={`cs-chip${on ? " cs-chip--on" : ""}${dead ? " cs-chip--dead" : ""}`}
      style={on ? { background: tint.bg, color: tint.fg } : undefined}
      aria-pressed={on}
      onClick={onToggle}
      data-tooltip={title}
    >
      {icon}
      {label}
      {count !== undefined && <span className="cs-chip-count">{count}</span>}
    </button>
  );
};

export const ChipRow: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => <div className="cs-chip-row">{children}</div>;

/* ── Sections ─────────────────────────────────────────────────────────
 * A heading over its choices, as on the Account and Settings screens. */

export const FilterSection: React.FC<{
  name: string;
  /** How many are chosen in it, beside the name. The card's badge is their sum. */
  count?: number;
  children: React.ReactNode;
}> = ({ name, count = 0, children }) => (
  <section className="cs-card-section">
    <h3 className="ui-panel-heading">
      {name}
      {count > 0 && <span className="ui-panel-count">{count}</span>}
    </h3>
    {children}
  </section>
);

/* ── Tiles ────────────────────────────────────────────────────────────
 * Choices as one block of joined tiles in a grid, like the rows in Settings. */

/** A switch: one of the Quick section, of Cloud and sharing, or a group. */
export const QuickTile: React.FC<{
  label: string;
  on: boolean;
  onToggle: () => void;
  count?: number;
  icon: React.ReactNode;
  /** The color of its icon, and of all of it while it is on. */
  hue?: string;
}> = ({ label, on, onToggle, count, icon, hue }) => (
  <button
    type="button"
    className={`ui-panel-tile${on ? " ui-panel-tile--on" : ""}${count === 0 && !on ? " ui-panel-tile--dead" : ""}`}
    style={hue ? ({ "--tile-hue": hue } as React.CSSProperties) : undefined}
    aria-pressed={on}
    onClick={onToggle}
  >
    <span className="ui-panel-tile-icon">{icon}</span>
    <span className="ui-panel-tile-name">{label}</span>
    {count !== undefined && <span className="ui-panel-tile-count">{count}</span>}
  </button>
);

/** The Quick section. Its tiles fill their lines, whatever number of them there is. */
export const QuickTiles: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div className="ui-panel-tiles ui-panel-tiles--quick">{children}</div>
);

/** One of several that can be ticked. */
const TickTile: React.FC<{
  label: string;
  on: boolean;
  onToggle: () => void;
  count?: number;
  icon: React.ReactNode;
}> = ({ label, on, onToggle, count, icon }) => (
  <label
    className={`ui-panel-tile${on ? " ui-panel-tile--on" : ""}${count === 0 && !on ? " ui-panel-tile--dead" : ""}`}
  >
    {icon}
    <span className="ui-panel-tile-name">{label}</span>
    {count !== undefined && <span className="ui-panel-tile-count">{count}</span>}
    <Checkbox checked={on} onChange={onToggle} />
  </label>
);

/** The owner pair, in one place so the clipboard, notes and Groups filters all
 *  offer the same two with the same words. Picking one clears the other:
 *  they are two halves of one set, and holding both on would mean everything. */
export const OwnerTiles: React.FC<{
  value: OwnerFilter;
  set: (v: OwnerFilter) => void;
  counts?: { mine?: number; others?: number };
}> = ({ value, set, counts }) => (
  <>
    <QuickTile
      label="Mine"
      on={value === "mine"}
      onToggle={() => set(value === "mine" ? "any" : "mine")}
      count={counts?.mine}
      icon={<ArrowUpIcon />}
    />
    <QuickTile
      label="From others"
      on={value === "others"}
      onToggle={() => set(value === "others" ? "any" : "others")}
      count={counts?.others}
      icon={<ArrowDownIcon />}
    />
  </>
);

/* ── Card shell ───────────────────────────────────────────────────────
 * A header that does not move, holding the one number a filter exists to
 * produce.
 *
 * The card does not scroll, except in a low window. A list you have to scroll cannot be read
 * at a glance, which is the only thing it is for - so when one column would
 * run long, the card widens into two rather than growing taller. Pass
 * `secondary` for the second column; screens with few sections leave it out
 * and stay one column wide. */

/** Kept free between the card and the edges of the screen it is on. */
const EDGE = 8;

interface FilterCardShellProps {
  /** How many items survive the filters. */
  matched: number;
  total: number;
  /** Sum of the section counts; drives whether Clear is live. */
  activeCount: number;
  onClear: () => void;
  onClose: () => void;
  children: React.ReactNode;
  /** Second column. Its presence is what widens the card. Its sections start level
   *  with those of the first, and its last one may reach past them. */
  secondary?: React.ReactNode;
}

export const FilterCardShell: React.FC<FilterCardShellProps> = ({
  matched,
  total,
  activeCount,
  onClear,
  onClose,
  children,
  secondary,
}) => {
  const card = useRef<HTMLDivElement>(null);
  // It opens from a button near the left, so where there is not enough room before the edge
  // of its pane it is moved back, and narrowed if that is not enough.
  useLayoutEffect(() => {
    const el = card.current;
    const bar = el?.closest(".layout-toggle-wrap");
    if (!el || !bar) return;
    const place = () => {
      el.style.marginLeft = "0";
      const least = bar.getBoundingClientRect().left + EDGE;
      const pane = bar.parentElement!.getBoundingClientRect().right;
      const right = Math.min(pane, window.innerWidth) - EDGE;
      el.style.maxWidth = `${right - least}px`;
      const { left } = el.getBoundingClientRect();
      el.style.marginLeft = `${Math.min(0, right - left - el.offsetWidth)}px`;
      // A name that is cut off is whole in its tooltip.
      for (const name of el.querySelectorAll<HTMLElement>(".ui-panel-tile-name")) {
        if (name.scrollWidth > name.clientWidth) name.dataset.tooltip = name.textContent ?? "";
        else delete name.dataset.tooltip;
      }
    };
    // The bar too: a screen can move it after the window has changed.
    const watch = new ResizeObserver(place);
    watch.observe(bar);
    window.addEventListener("resize", place);
    return () => {
      watch.disconnect();
      window.removeEventListener("resize", place);
    };
  }, []);
  return (
  <div
    ref={card}
    className={`cs-filter-card ui-float ui-float-tile ui-panel${
      secondary ? " cs-filter-card--wide" : ""
    }`}
  >
    <div className="ui-panel-head">
      <FilterIcon size="large" className="ui-panel-head-icon" />
      <span className="ui-panel-title">Filters</span>
      <span className="cs-card-result">
        {activeCount > 0 && (
          <>
            <b>{matched.toLocaleString("en-US")}</b> of{" "}
          </>
        )}
        {total.toLocaleString("en-US")} {total === 1 ? "item" : "items"}
      </span>
      <Button size="regular" onClick={onClear} disabled={activeCount === 0}>
        Clear
      </Button>
      <IconButton label="Close" size="regular" data-tooltip-pos="below" onClick={onClose}>
        <CloseIcon size="large" />
      </IconButton>
    </div>
    <div className="cs-card-body">
      <div className="cs-card-cols">
        <div className="cs-card-col">{children}</div>
        {secondary && <div className="cs-card-col">{secondary}</div>}
      </div>
    </div>
  </div>
  );
};

/* ── Types ── */

interface TypeGridProps {
  kinds: readonly DisplayKind[];
  selected: Set<DisplayKind>;
  onToggle: (k: DisplayKind) => void;
  counts?: CountMap;
}

export const TypeGrid: React.FC<TypeGridProps> = ({ kinds, selected, onToggle, counts }) => (
  <div className="ui-panel-tiles ui-panel-tiles--types">
    {kinds.map((k) => (
      <TickTile
        key={k}
        label={TYPE_LABELS[k]}
        on={selected.has(k)}
        onToggle={() => onToggle(k)}
        count={counts?.[k]}
        icon={
          <span className={`cs-type-icon type-pill type-pill--${k}`}>
            <TypeIcon type={k} size="regular" />
          </span>
        }
      />
    ))}
  </div>
);

/* ── Labels ── */

interface LabelChipsProps {
  labels: string[];
  selected: Set<string>;
  onToggle: (g: string) => void;
  counts?: CountMap;
  /** Chip placed before the labels, for a screen that needs the neutral
   *  state to be visible rather than implied by an empty selection. */
  leading?: React.ReactNode;
}

export const LabelChips: React.FC<LabelChipsProps> = ({
  labels,
  selected,
  onToggle,
  counts,
  leading,
}) => (
  <ChipRow>
    {leading}
    {labels.map((g) => {
      const c = labelColor(g);
      return (
        <FilterChip
          key={g}
          label={g}
          on={selected.has(g)}
          onToggle={() => onToggle(g)}
          count={counts?.[g]}
          color={c}
          icon={<LabelIcon name={g} />}
        />
      );
    })}
  </ChipRow>
);

/* ── Cloud and sharing ────────────────────────────────────────────────
 * Two pairs of opposites. None pressed shows everything, and pressing one lets
 * go of its opposite, since asking for both can only ever return nothing. */

/** Server-copy filter: either state, only uploaded, or only local. */
/** Who an item came from. `remoteKeys` holds every key that arrived from
 *  another member, so "mine" is the absence of an entry there rather than a
 *  field on the item - which is also why this is only offered while signed in.
 *
 *  Three states rather than one switch: "show me only what other people sent"
 *  and "show me only my own" are different questions, and a single "From
 *  others" toggle could ask just the first. */
export type OwnerFilter = "any" | "mine" | "others";

export type CloudFilter = "any" | "in" | "out";
/** Sharing filter: either state, in at least one group, or in none. */
export type ShareFilter = "any" | "shared" | "private";

interface CloudSectionProps {
  groups: Group[];
  cloudFilter: CloudFilter;
  setCloudFilter: (v: CloudFilter) => void;
  shareFilter: ShareFilter;
  setShareFilter: (v: ShareFilter) => void;
  selectedGroupIds: Set<string>;
  toggleGroup: (id: string) => void;
  /** Counts for the segment options and per group. */
  counts?: {
    inCloud?: number;
    localOnly?: number;
    shared?: number;
    notShared?: number;
    groups?: CountMap;
  };
}

export const CloudSection: React.FC<CloudSectionProps> = ({
  groups,
  cloudFilter,
  setCloudFilter,
  shareFilter,
  setShareFilter,
  selectedGroupIds,
  toggleGroup,
  counts,
}) => (
  <>
    <FilterSection
      name="Cloud and sharing"
      count={(cloudFilter === "any" ? 0 : 1) + (shareFilter === "any" ? 0 : 1)}
    >
      <div className="ui-panel-tiles ui-panel-tiles--pairs">
        <QuickTile
          label="In cloud"
          on={cloudFilter === "in"}
          onToggle={() => setCloudFilter(cloudFilter === "in" ? "any" : "in")}
          count={counts?.inCloud}
          icon={<CloudDoneIcon />}
        />
        <QuickTile
          label="Not in cloud"
          on={cloudFilter === "out"}
          onToggle={() => setCloudFilter(cloudFilter === "out" ? "any" : "out")}
          count={counts?.localOnly}
          icon={<CloudOffIcon />}
        />
        {/* With no groups, nothing is in one, so there is nothing to ask. */}
        {groups.length > 0 && (
          <>
            <QuickTile
              label="In a group"
              on={shareFilter === "shared"}
              onToggle={() => setShareFilter(shareFilter === "shared" ? "any" : "shared")}
              count={counts?.shared}
              icon={<PeopleIcon />}
            />
            <QuickTile
              label="Not in a group"
              on={shareFilter === "private"}
              onToggle={() => setShareFilter(shareFilter === "private" ? "any" : "private")}
              count={counts?.notShared}
              icon={<PersonIcon />}
            />
          </>
        )}
      </div>
    </FilterSection>

    {groups.length > 0 && (
      <FilterSection name="Groups" count={selectedGroupIds.size}>
        <div className="ui-panel-tiles ui-panel-tiles--groups">
          {groups.map((g) => (
            <QuickTile
              key={g.id}
              label={g.name}
              on={selectedGroupIds.has(g.id)}
              onToggle={() => toggleGroup(g.id)}
              count={counts?.groups?.[g.id]}
              icon={<GroupAvatar id={g.id} icon={g.icon} color={g.color} size="sm" />}
            />
          ))}
        </div>
      </FilterSection>
    )}
  </>
);

/* ── Date ─────────────────────────────────────────────────────────────
 * Presets, with Range revealing the two inputs. "Any time" is the default
 * so the neutral state reads as the absence of a filter - the old default
 * pre-filled today, which silently hid everything copied after midnight. */

export type DatePreset = "any" | "today" | "7d" | "range";

const DATE_PRESETS: { value: DatePreset; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "today", label: "Today" },
  { value: "7d", label: "7 days" },
  { value: "range", label: "Range" },
];

interface DateSectionProps {
  preset: DatePreset;
  setPreset: (p: DatePreset) => void;
  after: string;
  setAfter: (v: string) => void;
  before: string;
  setBefore: (v: string) => void;
}

export const DateSection: React.FC<DateSectionProps> = ({
  preset,
  setPreset,
  after,
  setAfter,
  before,
  setBefore,
}) => (
  <FilterSection name="Date" count={preset === "any" ? 0 : 1}>
    <Segmented
      size="regular"
      label="Date"
      value={preset}
      options={DATE_PRESETS}
      onChange={setPreset}
    />
    {preset === "range" && (
      <div className="cs-date-row">
        <TextField
          type="date"
          size="regular"
          className="cs-date-input"
          value={after}
          onChange={(e) => setAfter(e.target.value)}
          aria-label="After"
          data-tooltip="After"
        />
        <span className="cs-date-sep">-</span>
        <TextField
          type="date"
          size="regular"
          className="cs-date-input"
          value={before}
          onChange={(e) => setBefore(e.target.value)}
          aria-label="Before"
          data-tooltip="Before"
        />
      </div>
    )}
  </FilterSection>
);

/** The window a preset means, as `[after, before]` timestamps. */
export function dateWindow(
  preset: DatePreset,
  after: string,
  before: string,
): [number, number] {
  if (preset === "today") {
    const d = new Date();
    d.setHours(0, 0, 0, 0);
    return [d.getTime(), Infinity];
  }
  if (preset === "7d") return [sharedNow() - 7 * 86400000, Infinity];
  if (preset === "range") {
    return [
      after ? new Date(after + "T00:00:00").getTime() : -Infinity,
      before ? new Date(before + "T23:59:59.999").getTime() : Infinity,
    ];
  }
  return [-Infinity, Infinity];
}

/* ── Active filter strip ──────────────────────────────────────────────
 * The card is a dropdown, so once it closes a badge is all that is left,
 * and a badge can only say how many filters are on. This says which. */

interface ActiveFilterStripProps {
  names: string[];
  matched: number;
  total: number;
  onClear: () => void;
}

export const ActiveFilterStrip: React.FC<ActiveFilterStripProps> = ({
  names,
  matched,
  total,
  onClear,
}) => {
  if (names.length === 0) return null;
  return (
    <div className="cs-filter-strip">
      <span className="cs-filter-strip-tile">
        <FilterIcon size="regular" className="cs-filter-strip-icon" />
        Showing{" "}
        <span className="cs-filter-strip-count">
          {matched} of {total}
        </span>
      </span>
      <span className="cs-filter-strip-tile cs-filter-strip-names">
        <span>{names.join(", ")}</span>
      </span>
      <Button kind="quiet" className="cs-filter-strip-tile" onClick={onClear}>
        <CloseIcon size="regular" />
        Clear
      </Button>
    </div>
  );
};
