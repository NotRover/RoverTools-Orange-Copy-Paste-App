import React from "react";
import { SearchIcon, CloseIcon } from "../../icons";
import type { IconSize } from "../../../materialIcon";

export interface SettingsSection {
  /** The section element's id. */
  id: string;
  label: string;
  Icon: React.ComponentType<{ size?: IconSize }>;
}

/**
 * The left side of Settings: a search box, and one entry per section. Picking
 * one shows its page. While a search is on, no entry is lit; picking one ends
 * the search. An entry whose section holds a changed setting has a small mark.
 */
const SettingsNav: React.FC<{
  sections: SettingsSection[];
  active: string;
  /** Section ids holding a setting that is not at its default. */
  marked: string[];
  onSelect: (id: string) => void;
  query: string;
  onQuery: (q: string) => void;
}> = ({ sections, active, marked, onSelect, query, onQuery }) => {
  const searching = query.trim().length > 0;
  return (
    <nav className="set-nav" aria-label="Settings sections">
      <label className="set-nav-search">
        <SearchIcon />
        <input
          type="search"
          value={query}
          onChange={(e) => onQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onQuery("");
          }}
          placeholder="Search settings"
          spellCheck={false}
          aria-label="Search settings"
        />
        {searching && (
          <button
            type="button"
            className="set-nav-clear"
            onClick={() => onQuery("")}
            aria-label="Clear search"
          >
            <CloseIcon />
          </button>
        )}
      </label>
      <div className="set-nav-list">
        {sections.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={`set-nav-item${!searching && active === id ? " active" : ""}`}
            onClick={() => {
              onQuery("");
              onSelect(id);
            }}
            aria-current={!searching && active === id ? "page" : undefined}
          >
            <Icon size="xlarge" />
            {label}
            {marked.includes(id) && (
              <span
                className="set-nav-mark"
                data-tooltip="Holds a setting changed from the default"
                data-tooltip-pos="right"
              >
                *
              </span>
            )}
          </button>
        ))}
      </div>
    </nav>
  );
};

export default SettingsNav;
