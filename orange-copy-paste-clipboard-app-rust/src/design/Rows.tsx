import React from "react";
import "./controls.css";

/* Blocks of joined tiles and the rows in them. A row that is not a switch is a
 * `<div className="ui-row">` with a `RowInfo` and its control. */

/** Rows that belong together, under an optional heading. */
export const Block: React.FC<{
  title?: string;
  /** Words the search also finds these rows by, besides what they show. */
  words?: string;
  /** For a side panel, where a full row does not fit. */
  small?: boolean;
  children: React.ReactNode;
}> = ({ title, words, small = false, children }) => (
  <div className="ui-block" data-words={`${title ?? ""} ${words ?? ""}`}>
    {title && <h3 className="ui-block-title">{title}</h3>}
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

/** A row's name and the line under it. */
export const RowInfo: React.FC<{
  label: React.ReactNode;
  desc?: React.ReactNode;
  changed?: boolean;
}> = ({ label, desc, changed = false }) => (
  <span className="ui-row-info">
    <span className="ui-row-label">
      {label}
      <ChangedMark show={changed} />
    </span>
    {desc && <span className="ui-row-desc">{desc}</span>}
  </span>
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
  /** `SubToggle`s for what the switch covers. They fold away while it is off. */
  children?: React.ReactNode;
}> = ({ label, desc, active, defaultActive = active, onToggle, disabled, children }) => (
  <div className="ui-row ui-row--toggle">
    <button
      type="button"
      role="switch"
      aria-checked={active}
      className="ui-press"
      onClick={onToggle}
      disabled={disabled}
    >
      <RowInfo label={label} desc={desc} changed={active !== defaultActive} />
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
