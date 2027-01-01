import React, { memo, useEffect, useLayoutEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { ClipboardEntry } from "../../types";
import {
  fileNameFromPath,
  filePaths,
  isImageFile,
  resolveImageSrc,
  thumbSrc,
} from "../../types";
import { sharedNow } from "../../clock";
import type { PasteLayout } from "../../popupLayouts";
import { Button, IconButton, JoinedButtons } from "../../design/Button";
import { IconSwitch } from "../../design/Fields";
import { DegradedPill } from "../DegradedPill";
import { SecretContent, SecretMask, secretTitle, useSecretReveal } from "../entry-types/SecretContent";
import {
  CloseIcon,
  CopyIcon,
  HistoryIcon,
  PinIcon,
  QuestionMarkIcon,
  SearchIcon,
  SidePanelIcon,
} from "../icons";
import {
  DeleteButton,
  EntryChips,
  EntryIcon,
  EntryMark,
  entryLine,
  entryText,
  lengthOf,
  typeName,
} from "../popup-parts/PopupParts";
import "./pastePopupView.css";

/* How the paste popup looks, in its three layouts. It holds no state of the list, so
 * Settings draws the same thing as a preview. The heights of its parts are added up in
 * `paste_popup_size` in `state/popup_state.rs`. */

/** How many rows a number key pastes: 1 to 9, then 0. */
export const NUMBER_KEYS = 10;

/** Columns of the cards layout. */
export const CARD_COLUMNS = 3;

export type PasteTab = "recent" | "pinned";

const TABS = [
  { value: "recent" as const, name: "Recent", icon: <HistoryIcon size="regular" /> },
  { value: "pinned" as const, name: "Pinned", icon: <PinIcon size="regular" filled /> },
];

export interface PastePopupViewProps {
  layout: PasteLayout;
  /** What the list shows, already searched and narrowed. */
  entries: ClipboardEntry[];
  selected: number;
  /** How many there are to search. */
  total: number;
  tab: PasteTab;
  query: string;
  /** The side preview of Tiles. */
  previewOpen: boolean;
  /** The keyboard controls are on. Off, keys only search and close. */
  keys: boolean;
  /** The search box has the keyboard, so digits are typed instead of pasting. */
  typing: boolean;
  /** Alt held: the selected secret shows its text. */
  peek: boolean;
  /** No movement while the popup is being shown. */
  opening?: boolean;
  searchRef?: React.Ref<HTMLInputElement>;
  listRef?: React.Ref<HTMLDivElement>;
  rowRef?: (id: string, el: HTMLElement | null) => void;
  /** The pointer came over an item, or left it. */
  onHover: (index: number | null) => void;
  onPaste: (id: string) => void;
  onPin: (entry: ClipboardEntry) => void;
  onCopy: (id: string) => void;
  onDelete: (entry: ClipboardEntry) => void;
  onTab: (tab: PasteTab) => void;
  onQuery: (query: string) => void;
  onTyping: (typing: boolean) => void;
  onTogglePreview: () => void;
  onClose: () => void;
}

function age(ts: number): string {
  const diff = sharedNow() - ts;
  if (diff < 60_000) return "now";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)}m`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)}h`;
  return `${Math.floor(diff / 86_400_000)}d`;
}

/** The number key that pastes an item. Nothing with the keyboard controls off. */
const Key: React.FC<{ index: number; on: boolean }> = ({ index, on }) =>
  on ? (
    <span className={`pop-key${index < NUMBER_KEYS ? "" : " pop-key--none"}`}>
      {index < NUMBER_KEYS ? (index + 1) % NUMBER_KEYS : ""}
    </span>
  ) : null;

const Pinned: React.FC<{ entry: ClipboardEntry }> = ({ entry }) =>
  entry.pinned ? <PinIcon size="small" filled className="pp-pinned" /> : null;

/** A secret on one line: its dots, or its text while Alt is held on it. */
const SecretLine: React.FC<{ entry: ClipboardEntry; peek: boolean }> = ({ entry, peek }) => {
  const { text, show, hide } = useSecretReveal(entry.id);
  useEffect(() => {
    if (peek) void show();
    else hide();
  }, [peek, show, hide]);
  return (
    <span className="pp-secret">
      {text !== null ? (
        <span className="pop-cut">{text.replace(/[\r\n]+/g, " ")}</span>
      ) : (
        <SecretMask hint={entry.secret} compact />
      )}
    </span>
  );
};

/** The longest text that is drawn. What is pasted is always whole. */
const MAX_TEXT = 20_000;

/** An item in full, as far as it fits. */
const Preview: React.FC<{
  entry: ClipboardEntry;
  peek: boolean;
  onSize?: (size: string) => void;
}> = ({ entry, peek, onSize }) => {
  const files = entry.type === "file" ? filePaths(entry.content) : [];
  const picture =
    entry.type === "image"
      ? resolveImageSrc(entry.content, convertFileSrc)
      : files.length === 1 && isImageFile(files[0])
        ? convertFileSrc(files[0])
        : null;
  if (entry.secret) {
    return (
      <div className="pp-full pop-scroll">
        <div className="pop-secret-line">{secretTitle(entry)}</div>
        <SecretContent entry={entry} variant="full" peek={peek} />
      </div>
    );
  }
  if (picture) {
    return (
      <div className="pp-full pp-full--picture">
        <img
          src={picture}
          alt=""
          draggable={false}
          onLoad={(e) =>
            onSize?.(`${e.currentTarget.naturalWidth} x ${e.currentTarget.naturalHeight}`)
          }
        />
      </div>
    );
  }
  return (
    <p className="pp-full pop-scroll pop-text">
      {files.length > 0
        ? files.map(fileNameFromPath).join("\n")
        : entryText(entry).slice(0, MAX_TEXT)}
    </p>
  );
};

/** What a card shows of an item: its picture, or its first lines. */
const CardFace: React.FC<{ entry: ClipboardEntry; peek: boolean }> = ({ entry, peek }) => {
  const files = entry.type === "file" ? filePaths(entry.content) : [];
  const picture =
    entry.type === "image"
      ? thumbSrc(entry, convertFileSrc)
      : files.length === 1 && isImageFile(files[0])
        ? convertFileSrc(files[0])
        : null;
  if (picture) return <img className="pp-card-picture" src={picture} alt="" loading="lazy" decoding="async" draggable={false} />;
  if (entry.secret) {
    return (
      <div className="pp-card-text">
        <div className="pop-cut">{secretTitle(entry)}</div>
        <SecretLine entry={entry} peek={peek} />
      </div>
    );
  }
  return <p className="pop-text pp-card-text">{entryText(entry).trim().slice(0, 200)}</p>;
};

/** What the items call, read at the time of the click. */
type Handlers = React.RefObject<PastePopupViewProps>;

const Paste: React.FC<{ entry: ClipboardEntry; on: Handlers; size?: "regular" | "large" }> = ({
  entry,
  on,
  size = "regular",
}) => (
  <Button kind="primary" size={size} onClick={() => on.current.onPaste(entry.id)}>Paste</Button>
);

/** What can be done with an item besides pasting it. */
const Actions: React.FC<{
  entry: ClipboardEntry;
  on: Handlers;
  words?: boolean;
  size?: "small" | "regular";
}> = ({ entry, on, words = false, size = "regular" }) => {
  const pin = entry.pinned ? "Unpin" : "Pin";
  return (
    <JoinedButtons label="Actions">
      <Button
        size={size}
        className={words ? undefined : "ui-btn--icon"}
        aria-label={pin}
        aria-pressed={entry.pinned}
        data-tooltip={words ? undefined : pin}
        onClick={() => on.current.onPin(entry)}
      >
        <PinIcon size="regular" />
        {words && pin}
      </Button>
      <Button
        size={size}
        className={words ? undefined : "ui-btn--icon"}
        aria-label="Copy without pasting"
        data-tooltip="Copy without pasting"
        onClick={() => on.current.onCopy(entry.id)}
      >
        <CopyIcon size="regular" />
        {words && "Copy"}
      </Button>
      <DeleteButton words={words} size={size} onClick={() => on.current.onDelete(entry)} />
    </JoinedButtons>
  );
};

/** How many items are drawn before the popup shows. The rest follow at once. */
const FIRST_SHOWN = 24;

interface ItemProps {
  entry: ClipboardEntry;
  index: number;
  layout: PasteLayout;
  selected: boolean;
  /** Its preview shows beside the list, in Tiles. */
  previewOpen: boolean;
  peek: boolean;
  keys: boolean;
  on: Handlers;
}

const ITEM_CLASS = {
  tiles: "pop-tile pp-double",
  preview: "pop-tile pp-slim",
  cards: "pop-tile pp-card",
} as const;

/** An item of the list. A press anywhere on it but its buttons pastes it. */
const Item = memo<ItemProps>((props) => {
  const { entry, index, layout, on } = props;
  return (
    <div
      ref={(el) => on.current.rowRef?.(entry.id, el)}
      role="option"
      aria-selected={props.selected}
      className={`pp-item ${ITEM_CLASS[layout]}`}
      // Not on enter: a list that scrolls under a still pointer would select too.
      onMouseMove={() => on.current.onHover(index)}
      onMouseLeave={() => on.current.onHover(null)}
      onMouseDown={(ev) => {
        if (ev.button === 0 && !(ev.target as HTMLElement).closest("button, .pp-actions")) {
          on.current.onPaste(entry.id);
        }
      }}
    >
      <ItemBody {...props} />
    </div>
  );
});

const ItemBody: React.FC<ItemProps> = ({ entry, index, layout, selected, previewOpen, peek, keys, on }) => {
  const ago = age(entry.timestamp);
  if (layout === "preview") {
    return (
      <>
        <Key index={index} on={keys} />
        <EntryIcon entry={entry} />
        <span className="pp-title pop-cut">{entryLine(entry)}</span>
        {entry.secret && <SecretLine entry={entry} peek={false} />}
        <Pinned entry={entry} />
        <span className="pp-age">{ago}</span>
      </>
    );
  }
  if (layout === "cards") {
    return (
      <>
        <CardFace entry={entry} peek={peek} />
        <div className="pop-line pp-card-foot">
          <Key index={index} on={keys} />
          {selected ? (
            <div className="pop-line pop-grow pp-actions">
              <Actions entry={entry} on={on} size="small" />
            </div>
          ) : (
            <>
              <EntryIcon entry={entry} size="small" />
              <span className="pp-age pop-grow">{ago}</span>
              <Pinned entry={entry} />
            </>
          )}
        </div>
      </>
    );
  }
  return (
    <>
      <EntryMark entry={entry} />
      <div className="pop-grow">
        <div className="pp-title pop-cut">{entryLine(entry)}</div>
        <div className="pop-facts">
          {typeName(entry)}, {ago}
          {entry.secret && <SecretLine entry={entry} peek={peek} />}
          <Pinned entry={entry} />
        </div>
      </div>
      {selected && !previewOpen && (
        <div className="pop-line pp-actions">
          <Actions entry={entry} on={on} size="small" />
        </div>
      )}
      <Key index={index} on={keys} />
    </>
  );
};

export const PastePopupView: React.FC<PastePopupViewProps> = (props) => {
  const { layout, entries, selected, previewOpen, typing, peek, query } = props;
  const entry = entries[selected] as ClipboardEntry | undefined;

  // The pixel size of the picture in the preview, once it has loaded.
  const [size, setSize] = useState<{ id: string; text: string } | null>(null);

  const measure = (e: ClipboardEntry) =>
    lengthOf(e) ?? (size?.id === e.id ? size.text : typeName(e));
  const preview = (e: ClipboardEntry) => (
    <Preview key={e.id} entry={e} peek={peek} onSize={(text) => setSize({ id: e.id, text })} />
  );

  // The same object every time, so that an item is only drawn again when it changes.
  const on = useRef(props);
  useLayoutEffect(() => {
    on.current = props;
  });

  const search = (
    <>
      <SearchIcon size="large" className="pp-search-icon" />
      <input
        ref={props.searchRef}
        className="pp-search pop-grow"
        type="text"
        placeholder={`Search ${props.total} ${props.total === 1 ? "entry" : "entries"}`}
        aria-label="Search"
        value={query}
        spellCheck={false}
        onChange={(e) => props.onQuery(e.target.value)}
        onFocus={() => props.onTyping(true)}
        onBlur={() => props.onTyping(false)}
      />
      {query && (
        <IconButton label="Clear search" data-tooltip-pos="below" onClick={() => props.onQuery("")}>
          <CloseIcon size="small" />
        </IconButton>
      )}
      <DegradedPill />
    </>
  );
  const tabs = <IconSwitch label="List" value={props.tab} options={TABS} onChange={props.onTab} />;
  const close = (
    <IconButton
      kind="fill"
      size="regular"
      label="Close"
      data-tooltip-pos="below"
      onClick={props.onClose}
    >
      <CloseIcon size="small" />
    </IconButton>
  );

  const list = (className: string) =>
    entries.length === 0 ? (
      <div className="pp-empty">
        <SearchIcon size="panel" />
        {query
          ? "No matches"
          : props.tab === "pinned"
            ? "Nothing pinned yet"
            : "Nothing copied yet"}
      </div>
    ) : (
      <div ref={props.listRef} role="listbox" aria-label="Entries" className={`pop-scroll pp-list ${className}`}>
        {(props.opening ? entries.slice(0, FIRST_SHOWN) : entries).map((e, i) => (
          <Item
            key={e.id}
            entry={e}
            index={i}
            layout={layout}
            selected={i === selected}
            previewOpen={i === selected && previewOpen}
            peek={i === selected && peek}
            keys={props.keys}
            on={on}
          />
        ))}
      </div>
    );

  const window = (children: React.ReactNode) => (
    <div
      className={`pop pp pp--${layout}${typing ? " pp--typing" : ""}${props.opening ? " pp--opening" : ""}`}
      // The keyboard stays where it is, whatever is clicked.
      onMouseDown={(e) => {
        const at = e.target as HTMLElement;
        if (!at.closest("input, .pp-full") && !at.classList.contains("pop-scroll")) {
          e.preventDefault();
        }
      }}
    >
      {children}
    </div>
  );

  if (layout === "preview") {
    return window(
      <>
        <div className="pop-line">
          <div className="pop-tile pop-line pop-grow pp-box">{search}</div>
          {tabs}
          {close}
        </div>
        <div className="pop-tile pop-tile--solo pp-hero">
          {entry && (
            <>
              {preview(entry)}
              <div className="pop-line">
                <span className="pop-facts pop-grow">
                  {measure(entry)}
                  <EntryChips entry={entry} max={1} />
                </span>
                <Actions entry={entry} on={on} />
                <Paste entry={entry} on={on} />
              </div>
            </>
          )}
        </div>
        {list("pp-slims")}
      </>,
    );
  }

  if (layout === "cards") {
    return window(
      <>
        <div className="pop-line">
          <div className="pop-tile pop-line pop-grow pp-box">{search}</div>
          {tabs}
          {close}
        </div>
        {list("pp-cards")}
      </>,
    );
  }

  const hint = (key: string, does: string) => (
    <span><kbd>{key}</kbd> {does}</span>
  );
  return window(
    <>
      <div className="pop-tile pop-tile--solo pop-line pp-find">
        {search}
        {tabs}
        <JoinedButtons label="Popup">
          <IconButton
            kind="fill"
            size="regular"
            label={previewOpen ? "Hide preview" : "Show preview"}
            data-tooltip-pos="below"
            aria-pressed={previewOpen}
            onClick={props.onTogglePreview}
          >
            <SidePanelIcon size="regular" filled={previewOpen} />
          </IconButton>
          <span className="pp-help">
            <Button size="regular" className="ui-btn--icon" aria-label="How to use">
              <QuestionMarkIcon size="regular" />
            </Button>
            <ul className="pp-help-list">
              <li><b>Click</b> an entry to paste it</li>
              {props.keys ? (
                <>
                  <li><b>1 to 9, then 0</b> paste the first ten</li>
                  <li><b>A letter</b> starts a search. In the search box, digits are typed</li>
                  <li><b>Down</b> goes from the search box back to the list</li>
                  <li><b>Hold Alt</b> to see the selected secret</li>
                </>
              ) : (
                <li><b>Type</b> to search</li>
              )}
            </ul>
          </span>
        </JoinedButtons>
        {close}
      </div>
      <div className="pp-columns">
        {list("pp-doubles")}
        {previewOpen && entry && (
          <div className="pp-side">
            <div className="pop-tile pop-tile--solo pp-side-preview">
              {preview(entry)}
              <div className="pop-facts">
                {measure(entry)}
                <EntryChips entry={entry} max={1} />
              </div>
            </div>
            <div className="pop-tile pop-tile--solo pp-side-actions">
              <Paste entry={entry} on={on} size="large" />
              <div className="pop-line pop-fill"><Actions entry={entry} on={on} words /></div>
            </div>
          </div>
        )}
      </div>
      <div className="pop-tile pop-tile--solo pp-hints">
        {props.keys ? (
          <>
            {typing ? hint("Down", "back to the list") : hint("1-9, 0", "paste")}
            {hint("Enter", "paste selected")}
            {!typing && hint("Space", "preview")}
          </>
        ) : (
          <>
            {hint("Click", "paste")}
            {hint("Type", "search")}
          </>
        )}
        {hint("Esc", "close")}
      </div>
    </>,
  );
};
