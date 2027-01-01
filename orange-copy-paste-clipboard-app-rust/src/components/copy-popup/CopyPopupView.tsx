import React from "react";
import type { ClipboardEntry } from "../../types";
import type { PopupLayout } from "../../popupLayouts";
import { Button, IconButton, JoinedButtons } from "../../design/Button";
import { DegradedPill } from "../DegradedPill";
import {
  CloseIcon,
  KeyIcon,
  PinIcon,
  ShareIcon,
  TagIcon,
  TrashIcon,
} from "../icons";
import {
  DeleteButton,
  EntryChips,
  EntryIcon,
  EntryMark,
  entryLine,
  lengthOf,
  typeName,
  type SharedGroup,
} from "../popup-parts/PopupParts";
import "./copyPopupView.css";

/* How the copy popup looks, in its four layouts. It holds no state, so Settings draws
 * the same thing as a preview. */

export type CopyPanel = "labels" | "groups";

export interface CopyPopupViewProps {
  layout: PopupLayout;
  entry: ClipboardEntry;
  /** A small picture for a copied image file. */
  thumb?: string;
  /** The pixel size of a picture, once it has loaded. */
  measure?: string | null;
  groups: SharedGroup[];
  /** What was copied. */
  preview: React.ReactNode;
  /** The open list, in place of the preview. */
  panel: CopyPanel | null;
  picker: React.ReactNode;
  /** Keeps the popup from shrinking when a list takes the place of a taller preview. */
  panelHeight?: number;
  previewRef?: React.Ref<HTMLDivElement>;
  canBeSecret: boolean;
  disabled?: boolean;
  onPin: () => void;
  onPanel: (panel: CopyPanel) => void;
  onSecret: () => void;
  onDelete: () => void;
  onClose: () => void;
}

const PANEL_NAMES = { labels: "Labels", groups: "Share to group" };

export const CopyPopupView: React.FC<CopyPopupViewProps> = (props) => {
  const { layout, entry, groups, panel, picker, panelHeight, previewRef } = props;

  const actions = [
    {
      name: entry.pinned ? "Unpin" : "Pin",
      Icon: PinIcon,
      on: entry.pinned,
      run: props.onPin,
    },
    { name: "Labels", Icon: TagIcon, on: panel === "labels", run: () => props.onPanel("labels") },
    props.canBeSecret && {
      name: "Secret",
      Icon: KeyIcon,
      on: !!entry.secret,
      run: props.onSecret,
    },
    { name: "Share", Icon: ShareIcon, on: panel === "groups", run: () => props.onPanel("groups") },
  ].filter((a) => a !== false);

  const length = lengthOf(entry) ?? props.measure;
  const close = (
    <IconButton kind="fill" size="regular" label="Close" onClick={props.onClose}>
      <CloseIcon size="small" />
    </IconButton>
  );
  const facts = (named: boolean) => (
    <div className="pop-facts">
      {named && <span>{length ? `${typeName(entry)}, ${length}` : typeName(entry)}</span>}
      {!named && <span>{length || typeName(entry)}</span>}
      <EntryChips entry={entry} groups={groups} max={named ? 1 : 2} />
      <DegradedPill />
    </div>
  );
  const body = panel ? (
    <div className="cp-picker" style={{ minHeight: panelHeight }}>{picker}</div>
  ) : (
    <div className="cp-preview" ref={previewRef}>{props.preview}</div>
  );
  /** The actions as tiles: across the bottom with words, or down the side without. */
  const tiles = (words: boolean) => {
    const tile = (name: string, icon: React.ReactNode, run: () => void, extra?: object) => (
      <button
        key={name}
        type="button"
        className={`pop-tile cp-act${name === "Delete" ? " cp-act--danger" : ""}`}
        aria-label={name}
        data-tooltip={words ? undefined : name}
        data-tooltip-pos="left"
        disabled={props.disabled}
        onClick={run}
        {...extra}
      >
        {icon}
        {words && <span>{name}</span>}
      </button>
    );
    return (
      <>
        {actions.map((a) =>
          tile(a.name, <a.Icon size="large" />, a.run, { "aria-pressed": a.on }),
        )}
        {tile("Delete", <TrashIcon size="large" />, props.onDelete)}
      </>
    );
  };
  const buttons = (words: boolean) => (
    <JoinedButtons label="Actions">
      {actions.map((a) => (
        <Button
          key={a.name}
          size="regular"
          className={words ? undefined : "ui-btn--icon"}
          aria-label={a.name}
          aria-pressed={a.on}
          data-tooltip={words ? undefined : a.name}
          disabled={props.disabled}
          onClick={a.run}
        >
          <a.Icon size="regular" />
          {words && a.name}
        </Button>
      ))}
      <DeleteButton words={words} disabled={props.disabled} onClick={props.onDelete} />
    </JoinedButtons>
  );

  if (layout === "compact") {
    return (
      <div className="pop cp cp--compact">
        <div className="pop-line cp-bar">
          <EntryMark entry={entry} large src={props.thumb} />
          <div className="pop-grow">
            <div className="pop-name pop-cut">Copied</div>
            <div className="pop-facts">
              <span className="pop-cut">{entry.secret ? "Saved as a secret" : entryLine(entry)}</span>
              <DegradedPill />
            </div>
          </div>
          {buttons(false)}
        </div>
        {panel && <div className="pop-tile pop-tile--solo cp-body">{body}</div>}
      </div>
    );
  }

  if (layout === "preview") {
    return (
      <div className="pop cp cp--preview">
        <div className="pop-tile pop-tile--solo cp-body">
          <div className="pop-line">
            {!panel && <EntryIcon entry={entry} size="large" />}
            <span className="pop-name pop-grow">{panel ? PANEL_NAMES[panel] : "Copied"}</span>
            {panel ? (
              <Button size="regular" onClick={() => props.onPanel(panel)}>Done</Button>
            ) : (
              close
            )}
          </div>
          {body}
          {!panel && facts(false)}
        </div>
        <div className="pop-line pop-fill cp-under">{buttons(true)}</div>
      </div>
    );
  }

  if (layout === "cards") {
    return (
      <div className="pop cp cp--cards">
        <div className="cp-side">
          <div className="pop-tile cp-body">
            <div className="pop-line">
              <EntryIcon entry={entry} size="large" />
              <span className="pop-name pop-grow">{panel ? PANEL_NAMES[panel] : "Copied"}</span>
            </div>
            {body}
            {!panel && facts(false)}
          </div>
          <div className="cp-rail">
            <button
              type="button"
              className="pop-tile cp-act"
              aria-label="Close"
              data-tooltip="Close"
              data-tooltip-pos="left"
              onClick={props.onClose}
            >
              <CloseIcon size="regular" />
            </button>
            {tiles(false)}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="pop pop--tiles cp cp--tiles">
      <div className="pop-tile pop-tile--top pop-line cp-head">
        <EntryMark entry={entry} large src={props.thumb} />
        <div className="pop-grow">
          <div className="pop-name">Copied</div>
          {facts(true)}
        </div>
        {close}
      </div>
      <div className="pop-tile cp-body">{body}</div>
      <div className="cp-acts">{tiles(true)}</div>
    </div>
  );
};
