import React, { useEffect, useRef, useState } from "react";
import { PlusIcon, SearchIcon } from "../../icons";
import "./CardMenu.css";

export interface PickerRow {
  key: string;
  name: string;
  /** Whether the item already has this one. */
  active: boolean;
  /** Drawn before the name: a label's dot, a group's tile. */
  mark: React.ReactNode;
  /** Drawn after the name. */
  extra?: React.ReactNode;
  tooltip?: string;
  onPick: () => void;
}

interface SidePickerProps {
  /** What the list holds, for screen readers. */
  label: string;
  placeholder: string;
  rows: PickerRow[];
  /** Shown in place of the rows when there are none and nothing is typed. */
  emptyText?: string;
  /** Add what was typed as a new row. Absent when the list is fixed. */
  onAdd?: (name: string) => void;
  /** Why a typed name cannot be added, or null if it can. */
  addProblem?: (name: string) => string | null;
}

/**
 * A search box over a list where several rows can be on at once. The search
 * box keeps the focus: Up and Down move the highlight, Enter picks it.
 */
export const SidePicker: React.FC<SidePickerProps> = ({
  label,
  placeholder,
  rows,
  emptyText,
  onAdd,
  addProblem,
}) => {
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  // The highlighted row. Null until an arrow key or typing asks for one, so the
  // first row does not look picked when the menu opens.
  const [cursor, setCursor] = useState<number | null>(null);

  useEffect(() => inputRef.current?.focus({ preventScroll: true }), []);

  const typed = query.trim();
  const needle = typed.toLowerCase();
  const shown = rows.filter((r) => r.name.toLowerCase().includes(needle));
  const exact = rows.some((r) => r.name.toLowerCase() === needle);
  const problem = onAdd && typed && !exact ? (addProblem?.(typed) ?? null) : null;
  const canAdd = !!onAdd && !!typed && !exact && !problem;
  const count = shown.length + (canAdd ? 1 : 0);

  useEffect(() => {
    listRef.current
      ?.querySelector(".card-menu-pick--cursor")
      ?.scrollIntoView({ block: "nearest" });
  }, [cursor]);

  const add = () => {
    onAdd?.(typed);
    setQuery("");
    setCursor(null);
    inputRef.current?.focus({ preventScroll: true });
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    // Escape closes the menu. Every other key belongs to the search box, not to
    // the screen underneath.
    if (e.key === "Escape") return;
    e.stopPropagation();
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (count === 0) return;
      const step = e.key === "ArrowDown" ? 1 : -1;
      setCursor((c) => (c === null ? (step > 0 ? 0 : count - 1) : (c + step + count) % count));
    } else if (e.key === "Enter" && e.target === inputRef.current) {
      e.preventDefault();
      if (cursor === null || cursor >= count) return;
      if (cursor < shown.length) shown[cursor].onPick();
      else add();
    }
  };

  return (
    <div onKeyDown={handleKeyDown}>
      <div className="card-menu-search">
        <SearchIcon />
        <input
          ref={inputRef}
          type="text"
          value={query}
          placeholder={placeholder}
          aria-label={placeholder}
          spellCheck={false}
          onChange={(e) => {
            setQuery(e.target.value);
            setCursor(e.target.value.trim() ? 0 : null);
          }}
        />
      </div>
      <div ref={listRef} className="card-menu-picks" role="group" aria-label={label}>
        {shown.map((row, i) => (
          <button
            key={row.key}
            className={`card-menu-pick${row.active ? " card-menu-pick--active" : ""}${cursor === i ? " card-menu-pick--cursor" : ""}`}
            aria-pressed={row.active}
            data-tooltip={row.tooltip}
            data-tooltip-pos={row.tooltip ? "left" : undefined}
            onClick={row.onPick}
          >
            {row.mark}
            <span className="card-menu-pick-name">{row.name}</span>
            {row.extra}
          </button>
        ))}
        {canAdd && (
          <button
            className={`card-menu-pick${cursor === shown.length ? " card-menu-pick--cursor" : ""}`}
            onClick={add}
          >
            <PlusIcon />
            <span className="card-menu-pick-name">Add "{typed}"</span>
          </button>
        )}
        {shown.length === 0 && !canAdd && (
          <p className="card-menu-pick-note">
            {typed ? (problem ?? "No match") : emptyText}
          </p>
        )}
      </div>
    </div>
  );
};
