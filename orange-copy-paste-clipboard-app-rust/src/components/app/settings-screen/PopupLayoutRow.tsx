import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry } from "../../../types";
import {
  DEFAULT_LAYOUTS,
  LAYOUT_SETTINGS,
  POPUP_LAYOUTS,
  useLayoutChoice,
  type PasteLayout,
  type PopupLayout,
} from "../../../popupLayouts";
import { Segmented } from "../../../design/Fields";
import { RowInfo } from "../../../design/Rows";
import { CopyPopupView } from "../../copy-popup/CopyPopupView";
import { PastePopupView } from "../../paste-popup/PastePopupView";
import { useSwitch } from "./settingReads";
import "./popupLayoutRow.css";

/* The layout of a popup, picked with the popup itself shown under the choice. What is
 * shown is the real view with made-up entries, so it cannot differ from the popup. */

const PICTURE = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200"><rect width="320" height="200" fill="#8ec5ff"/><circle cx="246" cy="56" r="26" fill="#ffd166"/><path d="M0 200 96 78l70 86 42-48 112 84z" fill="#3a7d5c"/></svg>',
)}`;

const MINUTE = 60_000;

const samples = (): ClipboardEntry[] => {
  const entry = (minutes: number, rest: Partial<ClipboardEntry>): ClipboardEntry => ({
    id: `sample-${minutes}`,
    type: "text",
    content: "",
    timestamp: Date.now() - minutes * MINUTE,
    pinned: false,
    labels: [],
    ...rest,
  });
  return [
    entry(0, {
      content: "Meeting moved to Thursday at 3pm, room 204. Please bring the signed forms.",
      labels: ["Saved"],
    }),
    entry(7, { content: "https://example.com/orders/48213", pinned: true }),
    entry(22, { type: "image", content: PICTURE, name: "Lake photo" }),
    entry(64, { name: "Wi-Fi password", secret: {} }),
    entry(180, { type: "file", content: "C:\\Documents\\Invoice March.pdf" }),
    entry(1500, { content: "14 Garden Street, Flat 3" }),
  ];
};

const nothing = () => {};

const CopySample: React.FC<{ layout: PopupLayout; entry: ClipboardEntry }> = ({ layout, entry }) => (
  <CopyPopupView
    layout={layout}
    entry={entry}
    groups={[]}
    preview={<p className="pop-text">{entry.content}</p>}
    panel={null}
    picker={null}
    canBeSecret
    onPin={nothing}
    onPanel={nothing}
    onSecret={nothing}
    onDelete={nothing}
    onClose={nothing}
  />
);

const PasteSample: React.FC<{ layout: PasteLayout; entries: ClipboardEntry[]; keys: boolean }> = ({
  layout,
  entries,
  keys,
}) => (
  <PastePopupView
    layout={layout}
    entries={entries}
    selected={0}
    total={entries.length}
    tab="recent"
    query=""
    previewOpen
    keys={keys}
    typing={false}
    peek={false}
    onHover={nothing}
    onPaste={nothing}
    onPin={nothing}
    onCopy={nothing}
    onDelete={nothing}
    onTab={nothing}
    onQuery={nothing}
    onTyping={nothing}
    onTogglePreview={nothing}
    onClose={nothing}
  />
);

export const PopupLayoutRow: React.FC<{ popup: "copy" | "paste" }> = ({ popup }) => {
  const [layout, setLayout] = useLayoutChoice(popup);
  const [entries] = useState(samples);
  const [keys] = useSwitch("popup_keys");

  const pick = (next: PopupLayout) => {
    setLayout(next);
    invoke("set_setting", { key: LAYOUT_SETTINGS[popup], value: next }).catch(console.error);
  };

  return (
    <div className="ui-row ui-row--stack">
      <div className="ui-row-header popup-layout-head">
        <RowInfo label="Layout" changed={layout !== DEFAULT_LAYOUTS[popup]} />
        <Segmented
          label={`Layout of the ${popup} popup`}
          size="regular"
          value={layout}
          options={POPUP_LAYOUTS[popup]}
          onChange={pick}
        />
      </div>
      <div className={`popup-stage popup-stage--${popup}`} aria-hidden inert>
        <div key={layout} className={`popup-sample popup-sample--${popup}-${layout}`}>
          {popup === "copy" ? (
            <CopySample layout={layout} entry={entries[0]} />
          ) : (
            <PasteSample layout={layout as PasteLayout} entries={entries} keys={keys} />
          )}
        </div>
      </div>
    </div>
  );
};
