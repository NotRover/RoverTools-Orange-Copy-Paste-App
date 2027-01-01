import React from "react";
import { SearchField } from "../../../design/Fields";
import type { IconSize } from "../../../materialIcon";

export interface SettingsSection {
  /** The section element's id. */
  id: string;
  label: string;
  Icon: React.ComponentType<{ size?: IconSize }>;
}

/** The names of the pages, one of them open. Settings and the guide have one. */
export const SectionList: React.FC<{
  sections: SettingsSection[];
  /** None, while a search shows several. */
  active?: string;
  marked?: string[];
  onSelect: (id: string) => void;
}> = ({ sections, active, marked = [], onSelect }) => (
  <div className="set-nav-list">
    {sections.map(({ id, label, Icon }) => (
      <button
        key={id}
        type="button"
        className={`set-nav-item${active === id ? " active" : ""}`}
        onClick={() => onSelect(id)}
        aria-current={active === id ? "page" : undefined}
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
);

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
      <SearchField
        size="xlarge"
        placeholder="Search settings"
        value={query}
        onChange={onQuery}
      />
      <SectionList
        sections={sections}
        active={searching ? undefined : active}
        marked={marked}
        onSelect={(id) => {
          onQuery("");
          onSelect(id);
        }}
      />
    </nav>
  );
};

export default SettingsNav;
