import React, { useRef, useState } from "react";
import { useClickOutside } from "../../../hooks/useClickOutside";
import { CheckIcon, ChevronDownIcon } from "../../icons";
import { ChangedMark } from "./ChangedMark";
import ShortcutRecorder from "./ShortcutRecorder";

/* The parts a Settings page is made of: blocks of joined tiles, and the rows
 * in them. `SettingsScreen.css` draws them. */

/** One page of Settings. A page that is not shown stays mounted, so the search
 *  can look through it and its rows keep their state. */
export const Section: React.FC<{
  id: string;
  title: string;
  shown: boolean;
  children: React.ReactNode;
}> = ({ id, title, shown, children }) => (
  <section className="set-section" id={id} hidden={!shown}>
    <h2 className="set-section-name">{title}</h2>
    {children}
  </section>
);

/** Rows that belong together, under an optional heading. */
export const Block: React.FC<{
  title?: string;
  /** Words the search also finds these rows by, besides what they show. */
  words?: string;
  children: React.ReactNode;
}> = ({ title, words, children }) => (
  <div className="set-block" data-words={`${title ?? ""} ${words ?? ""}`}>
    {title && <h3 className="set-block-title">{title}</h3>}
    <div className="set-group">{children}</div>
  </div>
);

/** A row's name and the line under it. */
export const RowInfo: React.FC<{
  label: string;
  desc?: React.ReactNode;
  changed?: boolean;
}> = ({ label, desc, changed = false }) => (
  <span className="set-row-info">
    <span className="set-row-label">
      {label}
      <ChangedMark show={changed} />
    </span>
    {desc && <span className="set-row-desc">{desc}</span>}
  </span>
);

/** An on/off setting. The whole row is the switch. */
export const ToggleRow: React.FC<{
  label: string;
  desc?: string;
  active: boolean;
  /** The value a fresh install has; the row is marked while `active` differs. */
  defaultActive: boolean;
  onToggle: () => void;
  disabled?: boolean;
  /** `SubToggle`s for what the switch covers. They fold away while it is off. */
  children?: React.ReactNode;
}> = ({ label, desc, active, defaultActive, onToggle, disabled, children }) => (
  <div className="set-row set-row--toggle">
    <button
      type="button"
      role="switch"
      aria-checked={active}
      className="set-press"
      onClick={onToggle}
      disabled={disabled}
    >
      <RowInfo label={label} desc={desc} changed={active !== defaultActive} />
      <span className="set-switch" aria-hidden />
    </button>
    {children && (
      <div className={`set-fold${active ? " open" : ""}`} inert={!active}>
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
    className="set-press set-press--sub"
    onClick={onToggle}
  >
    <RowInfo label={label} changed={active !== defaultActive} />
    <span className="set-switch" aria-hidden />
  </button>
);

/** A shortcut setting: click the keys to record a new combo. */
export const ShortcutRow: React.FC<{
  label: string;
  desc?: string;
  hotkey: { keys: string[]; isDefault: boolean };
  disabled?: boolean;
  onRecord: (accelerator: string) => Promise<void>;
  onReset: () => void;
}> = ({ label, desc, hotkey, disabled, onRecord, onReset }) => (
  <div className="set-row">
    <RowInfo label={label} desc={desc} changed={!hotkey.isDefault} />
    <div className="set-shortcut-wrap">
      {!hotkey.isDefault && (
        <button
          type="button"
          className="settings-action-btn"
          onClick={onReset}
          disabled={disabled}
          data-tooltip="Back to the default shortcut"
        >
          Reset
        </button>
      )}
      <ShortcutRecorder keys={hotkey.keys} disabled={disabled} onRecord={onRecord} />
    </div>
  </div>
);

export const NumberSelect: React.FC<{
  label: string;
  value: number;
  options: number[];
  onChange: (val: number) => void;
}> = ({ label, value, options, onChange }) => {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useClickOutside(ref, open, () => setOpen(false));

  return (
    <div className={`settings-select-wrap${open ? " open" : ""}`} ref={ref}>
      <button
        className="settings-select-trigger"
        onClick={() => setOpen((v) => !v)}
        type="button"
        aria-label={`${label}: ${value}`}
        aria-expanded={open}
      >
        <span>{value}</span>
        <ChevronDownIcon className="settings-select-chevron" />
      </button>
      {open && (
        <div className="settings-select-list">
          {options.map((n) => (
            <button
              key={n}
              type="button"
              className={`settings-select-option${n === value ? " active" : ""}`}
              onClick={() => {
                onChange(n);
                setOpen(false);
              }}
            >
              {n}
              {n === value && <CheckIcon size="small" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
};
