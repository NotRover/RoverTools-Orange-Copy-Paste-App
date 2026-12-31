import React from "react";
import { CardSyncedIcon } from "../components/cardIcons";
import { ChevronDownIcon } from "../components/icons";
import "./controls.css";

/* Blocks of joined tiles and the rows in them. A row that is not a switch is a
 * `<div className="ui-row">` with a `RowInfo` and its control. */

/** Rows that belong together, under an optional heading. */
export const Block: React.FC<{
  title?: string;
  /** How many there are, beside the heading. */
  count?: number;
  /** Words the search also finds these rows by, besides what they show. */
  words?: string;
  /** For a side panel, where a full row does not fit. */
  small?: boolean;
  children: React.ReactNode;
}> = ({ title, count, words, small = false, children }) => (
  <div className="ui-block" data-words={`${title ?? ""} ${words ?? ""}`}>
    {title && (
      <h3 className="ui-block-title">
        {title}
        {count !== undefined && <span className="ui-block-count">{count}</span>}
      </h3>
    )}
    <div className={`ui-group${small ? " ui-group--small" : ""}`}>{children}</div>
  </div>
);

/** The yellow asterisk after a label whose setting is not at its default. */
export const ChangedMark: React.FC<{ show: boolean }> = ({ show }) =>
  show ? (
    <span
      className="ui-mark"
      data-tooltip="Changed from the default"
      data-tooltip-pos="top"
      aria-label="Changed from the default"
    >
      *
    </span>
  ) : null;

/** The cloud after a label whose setting is the same on all of the user's devices. */
const SyncedMark: React.FC = () => (
  <span
    className="ui-synced"
    role="img"
    data-tooltip="Syncs to your signed-in devices"
    data-tooltip-pos="top"
    aria-label="Syncs to your signed-in devices"
  >
    <CardSyncedIcon size="large" />
  </span>
);

/** A row's name and the line under it. */
export const RowInfo: React.FC<{
  label: React.ReactNode;
  desc?: React.ReactNode;
  changed?: boolean;
  synced?: boolean;
}> = ({ label, desc, changed = false, synced = false }) => (
  <span className="ui-row-info">
    <span className="ui-row-label">
      {label}
      <ChangedMark show={changed} />
      {synced && <SyncedMark />}
    </span>
    {desc && <span className="ui-row-desc">{desc}</span>}
  </span>
);

/** The square an icon stands on at the start of a row. */
export const IconTile: React.FC<{ on?: boolean; children: React.ReactNode }> = ({
  on = false,
  children,
}) => <span className={`ui-icon-tile${on ? " ui-icon-tile--on" : ""}`}>{children}</span>;

/** A row that opens to show more under it. Rows with the same `name` close each
 *  other. It keeps track of itself unless it is given `open`. */
export const OpenRow: React.FC<{
  name: string;
  /** What it starts with, such as an `IconTile`. */
  lead?: React.ReactNode;
  label: React.ReactNode;
  desc?: React.ReactNode;
  /** Shown at the end, such as a total. */
  value?: React.ReactNode;
  open?: boolean;
  onToggle?: (open: boolean) => void;
  children: React.ReactNode;
}> = ({ name, lead, label, desc, value, open, onToggle, children }) => (
  <details
    name={name}
    className="ui-open-row"
    open={open}
    onToggle={(e) => onToggle?.(e.currentTarget.open)}
  >
    <summary className="ui-press">
      <span className="ui-open-lead">
        {lead}
        <RowInfo label={label} desc={desc} />
      </span>
      {value !== undefined && <span className="ui-open-value">{value}</span>}
      <ChevronDownIcon size="large" className="ui-open-arrow" />
    </summary>
    {children}
  </details>
);

/** An on/off setting. The whole row is the switch. */
export const ToggleRow: React.FC<{
  label: React.ReactNode;
  desc?: React.ReactNode;
  active: boolean;
  /** The value a fresh install has; the row is marked while `active` differs.
   *  Left out, the row is never marked. */
  defaultActive?: boolean;
  onToggle: () => void;
  disabled?: boolean;
  /** It is the same on all of the user's devices. */
  synced?: boolean;
  /** `SubToggle`s for what the switch covers. They fold away while it is off. */
  children?: React.ReactNode;
}> = ({ label, desc, active, defaultActive = active, onToggle, disabled, synced, children }) => (
  <div className="ui-row ui-row--toggle">
    <button
      type="button"
      role="switch"
      aria-checked={active}
      className="ui-press"
      onClick={onToggle}
      disabled={disabled}
    >
      <RowInfo label={label} desc={desc} changed={active !== defaultActive} synced={synced} />
      <span className="ui-switch" aria-hidden />
    </button>
    {children && (
      <div className={`ui-fold${active ? " open" : ""}`} inert={!active}>
        <div>{children}</div>
      </div>
    )}
  </div>
);

/** A switch under another one, for a part of what that one covers. */
export const SubToggle: React.FC<{
  label: string;
  active: boolean;
  defaultActive: boolean;
  onToggle: () => void;
}> = ({ label, active, defaultActive, onToggle }) => (
  <button
    type="button"
    role="switch"
    aria-checked={active}
    className="ui-press ui-press--sub"
    onClick={onToggle}
  >
    <RowInfo label={label} changed={active !== defaultActive} />
    <span className="ui-switch" aria-hidden />
  </button>
);
