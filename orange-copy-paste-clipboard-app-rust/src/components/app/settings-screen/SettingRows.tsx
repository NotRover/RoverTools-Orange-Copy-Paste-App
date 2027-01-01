import React from "react";
import { Button } from "../../../design/Button";
import { RowInfo } from "../../../design/Rows";
import ShortcutRecorder from "./ShortcutRecorder";

/* The parts only Settings has. Blocks, rows and switches are in src/design. */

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

/** A shortcut setting: click the keys to record a new combo. */
export const ShortcutRow: React.FC<{
  label: string;
  desc?: string;
  hotkey: { keys: string[]; isDefault: boolean };
  disabled?: boolean;
  onRecord: (accelerator: string) => Promise<void>;
  onReset: () => void;
}> = ({ label, desc, hotkey, disabled, onRecord, onReset }) => (
  <div className="ui-row">
    <RowInfo label={label} desc={desc} changed={!hotkey.isDefault} />
    <div className="set-shortcut-wrap">
      {!hotkey.isDefault && (
        <Button
          onClick={onReset}
          disabled={disabled}
          data-tooltip="Back to the default shortcut"
        >
          Reset
        </Button>
      )}
      <ShortcutRecorder keys={hotkey.keys} disabled={disabled} onRecord={onRecord} />
    </div>
  </div>
);
