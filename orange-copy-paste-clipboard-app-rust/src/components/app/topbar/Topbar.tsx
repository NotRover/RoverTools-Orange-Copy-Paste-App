import React, { useRef, useState } from "react";
import { useClickOutside } from "../../../hooks/useClickOutside";
import type { ClipboardEntry } from "../../../types";
import type { SortMode } from "../sort-options";
import { SORT_OPTIONS } from "../sort-options";
import LabelManagerCard from "../clipboard-screen/label-manager/LabelManagerCard";
import {
  TilesIcon,
  SingleColumnIcon,
  GridIcon,
  ChevronDownIcon,
  TagIcon,
  SearchIcon,
  CloseIcon,
} from "../../icons";
import "./Topbar.css";

export const CLIPBOARD_LAYOUTS = ["tiles", "single", "list"] as const;
export type ClipboardLayout = (typeof CLIPBOARD_LAYOUTS)[number];
export const isClipboardLayout = (v: unknown): v is ClipboardLayout =>
  CLIPBOARD_LAYOUTS.includes(v as ClipboardLayout);

// Shell

interface TopbarProps {
  leftSlot?: React.ReactNode;
  rightSlot?: React.ReactNode;
  searchQuery: string;
  onSearchChange: (value: string) => void;
  searchPlaceholder?: string;
  searchInputRef?: React.RefObject<HTMLInputElement | null>;
}

const Topbar: React.FC<TopbarProps> = ({
  leftSlot,
  rightSlot,
  searchQuery,
  onSearchChange,
  searchPlaceholder = "Search...",
  searchInputRef: externalRef,
}) => {
  const internalRef = useRef<HTMLInputElement>(null);
  const inputRef = externalRef ?? internalRef;

  return (
    <div className="layout-toggle-wrap">
      <div className="cs-toolbar-left cs-toolbar-slot">
        {leftSlot}
      </div>

      <div className={`cs-inline-search${searchQuery ? " cs-inline-search--active" : ""}`}>
        <SearchIcon size="large" className="cs-inline-search-icon" />
        <input
          ref={inputRef}
          type="text"
          className="cs-inline-search-input"
          placeholder={searchPlaceholder}
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
        />
        {searchQuery && (
          <button
            className="cs-inline-search-clear"
            onClick={() => {
              onSearchChange("");
              inputRef.current?.focus();
            }}
          >
            <CloseIcon size="small" />
          </button>
        )}
      </div>

      <div className="cs-toolbar-right cs-toolbar-slot">
        {rightSlot}
      </div>
    </div>
  );
};

export default Topbar;

// Reusable sub-components

export const SortDropdown: React.FC<{
  sort: SortMode;
  onSortChange: (s: SortMode) => void;
}> = ({ sort, onSortChange }) => {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const current = SORT_OPTIONS.find((s) => s.id === sort);

  useClickOutside(ref, open, () => setOpen(false));

  return (
    <div className="sort-dropdown" ref={ref}>
      <button
        className={`cs-tb-btn${open ? " cs-tb-btn--open" : ""}`}
        onClick={() => {
          if (!open) document.dispatchEvent(new Event("tooltip:hide"));
          setOpen((v) => !v);
        }}
        data-tooltip={`Sort: ${current?.label}`}
        data-tooltip-pos="below"
      >
        {current && <current.Icon size="large" />}
        <ChevronDownIcon className="sort-chevron" />
      </button>
      {open && (
        <div className="sort-dropdown-menu">
          {SORT_OPTIONS.map((s) => (
            <button
              key={s.id}
              className={`sort-dropdown-item${sort === s.id ? " sort-dropdown-item--active" : ""}`}
              onClick={() => {
                onSortChange(s.id);
                setOpen(false);
              }}
            >
              <s.Icon />
              <span>{s.label}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
};

export const LayoutSegment: React.FC<{
  layout: ClipboardLayout;
  onLayoutChange: (l: ClipboardLayout) => void;
  /** Show the single-column option (clipboard screen only). */
  showSingle?: boolean;
  /** Tooltips for the two shared options. The Groups feed calls the same two
   *  layouts cards and rows, so it names them itself. */
  tilesLabel?: string;
  listLabel?: string;
  /** Same slot, different shape: columns on the clipboard, rows on Groups. */
  listIcon?: React.ReactNode;
}> = ({
  layout,
  onLayoutChange,
  showSingle,
  tilesLabel = "Tiles view",
  listLabel = "Grid view",
  listIcon = <GridIcon size="large" />,
}) => {
  const sliderTransform = showSingle
    ? layout === "single"
      ? "translateX(200%)"
      : layout === "list"
        ? "translateX(100%)"
        : "translateX(0)"
    : layout === "list"
      ? "translateX(100%)"
      : "translateX(0)";

  return (
    <div className={`cs-layout-segment${showSingle ? " cs-layout-segment--3" : ""}`}>
      <div className="cs-layout-slider" style={{ transform: sliderTransform }} />
      <button
        className={`cs-layout-seg-btn${layout === "tiles" ? " cs-layout-seg-btn--active" : ""}`}
        onClick={() => onLayoutChange("tiles")}
        data-tooltip={tilesLabel}
        data-tooltip-pos="below"
      >
        <TilesIcon size="large" />
      </button>
      <button
        className={`cs-layout-seg-btn${layout === "list" ? " cs-layout-seg-btn--active" : ""}`}
        onClick={() => onLayoutChange("list")}
        data-tooltip={listLabel}
        data-tooltip-pos="below"
      >
        {listIcon}
      </button>
      {showSingle && (
        <button
          className={`cs-layout-seg-btn${layout === "single" ? " cs-layout-seg-btn--active" : ""}`}
          onClick={() => onLayoutChange("single")}
          data-tooltip="Single column"
          data-tooltip-pos="below"
        >
          <SingleColumnIcon size="large" />
        </button>
      )}
    </div>
  );
};

export const LabelsButton: React.FC<{
  availableLabels: string[];
  entries: ClipboardEntry[];
  onAddLabel: (name: string) => void;
  onDeleteLabel: (name: string) => void;
  onRenameLabel: (oldName: string, newName: string) => void;
  disabled?: boolean;
}> = ({
  availableLabels,
  entries,
  onAddLabel,
  onDeleteLabel,
  onRenameLabel,
  disabled,
}) => {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useClickOutside(ref, open, () => setOpen(false));

  return (
    <div className="sort-dropdown" ref={ref}>
      <button
        className={`cs-tb-btn${open ? " cs-tb-btn--open" : ""}`}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={() => {
          if (disabled) return;
          if (!open) document.dispatchEvent(new Event("tooltip:hide"));
          setOpen((v) => !v);
        }}
        disabled={disabled}
        data-tooltip="Labels"
        data-tooltip-pos="below"
      >
        <TagIcon size="large" />
        {availableLabels.length > 0 && (
          <span className="cs-tb-badge">{availableLabels.length}</span>
        )}
      </button>
      {open && (
        <LabelManagerCard
          labels={availableLabels}
          entries={entries}
          onAddLabel={onAddLabel}
          onDeleteLabel={onDeleteLabel}
          onRenameLabel={onRenameLabel}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
};
