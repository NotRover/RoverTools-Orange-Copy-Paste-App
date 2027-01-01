/**
 * One clipboard entry, opened for reading: its name, its content, and how it is being
 * looked at. The clipboard screen and the Groups screen both open an entry with these,
 * so it looks the same in a group as at home. What can be done with it is up to each.
 */

import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { Fact } from "../../view-toolbar/ViewToolbar";
import type { ClipboardEntry } from "../../../../types";
import {
  deriveDisplayKind,
  fileCount,
  fileNameFromPath,
  filePaths,
  htmlFragment,
  imageDisplayName,
  isImageFile,
  isVideoFile,
  resolveImageSrc,
  whenText,
} from "../../../../types";
import { sanitizeHtml } from "../sanitize-html";
import { FileEntryList } from "../../../entry-types/FileEntryList";
import VideoPlayer from "../entry-card/VideoPlayer";
import {
  TEXT_ZOOM_STEPS,
  ToolbarZoom,
  stepZoom,
} from "../../view-toolbar/ViewToolbar";
import { ZoomImage } from "../../../common/ZoomImage";
import {
  useMissingFiles,
} from "../../../../hooks/useFileMeta";
import { EntryTypePill } from "../../../entry-types/EntryTypePill";
import { CodeIcon, WrapTextIcon } from "../../../icons";
import "./EntryViewer.css";
import { SecretContent, SecretPill, secretTitle } from "../../../entry-types/SecretContent";
import { Button, JoinedButtons } from "../../../../design/Button";

/** Zoom stops for a picture: a multiple of the file's own pixels, so this range
 *  goes far past anything you would read text at. The text stops are the shared
 *  bar's, since every reading screen holds text to the same sizes. */
const ZOOM_STEPS = [0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4];

/** How much is in it. */
function entryCounts(entry: ClipboardEntry): string[] {
  // A secret's size is part of what stays hidden.
  if (entry.secret) return [];
  if (entry.type === "text" || entry.type === "html") {
    const lines = entry.content.split("\n").length;
    const chars = entry.content.length;
    return [
      `${lines.toLocaleString()} ${lines === 1 ? "line" : "lines"}`,
      `${chars.toLocaleString()} ${chars === 1 ? "character" : "characters"}`,
    ];
  }
  return [];
}

/** What a picture or a video is called. Other files have their names on the page. */
function mediaName(entry: ClipboardEntry): string | undefined {
  if (entry.type === "image") return entry.name?.trim();
  const paths = entry.type === "file" ? filePaths(entry.content) : [];
  return paths.length === 1 && (isImageFile(paths[0]) || isVideoFile(paths[0]))
    ? fileNameFromPath(paths[0])
    : undefined;
}

/** The chip with its type, and with how many there are for a list of files. */
export const EntryType: React.FC<{ entry: ClipboardEntry; opens?: boolean }> = ({
  entry,
  opens,
}) =>
  entry.secret ? (
    <SecretPill opens={opens} />
  ) : (
    <EntryTypePill kind={deriveDisplayKind(entry)} count={fileCount(entry)} opens={opens} />
  );

/** The exact moment. How long ago stands beside it; this is the one that answers
 *  "which of these two did I copy first". The year only when it is not this one. */
function absoluteTime(ts: number): string {
  const d = new Date(ts);
  return d.toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    ...(d.getFullYear() !== new Date().getFullYear() && { year: "numeric" }),
    hour: "numeric",
    minute: "2-digit",
  });
}

/** The second line of the head. The last ones go when there is no room. */
export const entryFacts = (entry: ClipboardEntry, relTime: string): Fact[] => {
  const tip = whenText("Copied", entry.timestamp);
  const facts = [
    mediaName(entry),
    { text: absoluteTime(entry.timestamp), tip },
    { text: relTime, tip },
    ...entryCounts(entry),
  ];
  return facts.filter((fact): fact is Fact => !!fact);
};

// -- Bodies, one per kind ----------------------------------------------

const TextBody: React.FC<{
  content: string;
  wrap: boolean;
  scale: number;
}> = ({ content, wrap, scale }) => (
  <pre
    className={`cv-text${wrap ? "" : " cv-text--nowrap"}`}
    style={scale === 1 ? undefined : { fontSize: `calc(var(--font-large) * ${scale})` }}
  >
    {content}
  </pre>
);

const HtmlBody: React.FC<{
  content: string;
  source: boolean;
  scale: number;
}> = ({ content, source, scale }) => {
  const html = useMemo(() => sanitizeHtml(htmlFragment(content)), [content]);
  if (source) {
    return (
      <pre
        className="cv-text"
        style={scale === 1 ? undefined : { fontSize: `calc(var(--font-large) * ${scale})` }}
      >
        {htmlFragment(content)}
      </pre>
    );
  }
  return (
    <div
      className="cv-html"
      data-open-links
      style={scale === 1 ? undefined : { fontSize: `calc(var(--font-xlarge) * ${scale})` }}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
};

const FileBody: React.FC<{
  paths: string[];
  zoom: number | null;
  onZoom: (zoom: number | null) => void;
}> = ({ paths, zoom, onZoom }) => {
  const missing = useMissingFiles(paths);
  const single = paths.length === 1 ? paths[0] : null;

  // One file that is an image or a video is worth showing, not listing.
  if (
    single &&
    !missing.has(single) &&
    (isImageFile(single) || isVideoFile(single))
  ) {
    if (isImageFile(single)) {
      return (
        <ZoomImage
          src={convertFileSrc(single)}
          alt={fileNameFromPath(single)}
          zoom={zoom}
          onZoom={onZoom}
        />
      );
    }
    return (
      <div className="cv-media">
        <VideoPlayer src={convertFileSrc(single)} className="cv-media-img" />
      </div>
    );
  }

  return <FileEntryList paths={paths} />;
};

// -- How the entry is being looked at ---------------------------------

export interface EntryView {
  /** A picture is the content, not an illustration of it, so it gets the whole
   *  panel rather than the measure the text bodies are held to. */
  isMedia: boolean;
  paths: string[];
  /** Whether this kind of entry has a second way of being shown at all. */
  hasAlt: boolean;
  alt: boolean;
  toggleAlt: () => void;
  /** Which zoom, if any, the toolbar control drives. A list of file rows has
   *  nothing to zoom. */
  zoomKind: "image" | "text" | null;
  zoomLabel: string;
  atDefault: boolean;
  zoomIn: () => void;
  zoomOut: () => void;
  /** Ctrl+0: to fit for a picture, 100% for text. */
  zoomReset: () => void;
  /** The level between the two. For a picture it switches between fit and its own
   *  pixels. */
  zoomToggle: () => void;
  toggleTooltip: string;
  imageZoom: number | null;
  setImageZoom: (zoom: number | null) => void;
  textZoom: number;
}

/** The reading state for one entry: which of the two views is showing, and at
 *  what size. */
export function useEntryView(entry: ClipboardEntry): EntryView {
  // Rich text gets a source view, plain text a wrap switch. One slot in the
  // toolbar, whichever applies.
  const [alt, setAlt] = useState(false);
  // Two zooms, because they answer different questions. An image zoom is a
  // multiple of the file's own pixels and starts at "fit the window"; a text
  // zoom is a reading size and starts at 100%.
  const [imageZoom, setImageZoom] = useState<number | null>(null);
  const [textZoom, setTextZoom] = useState(1);
  // Whether the picture's zoom was reached step by step. It decides only what the
  // level reads: 1x is "Original" from the switch and "100%" from a step.
  const [stepped, setStepped] = useState(false);

  const paths = entry.type === "file" ? filePaths(entry.content) : [];
  const isMedia =
    entry.type === "image" ||
    (entry.type === "file" &&
      paths.length === 1 &&
      (isImageFile(paths[0]) || isVideoFile(paths[0])));

  const isText = !entry.secret && (entry.type === "html" || entry.type === "text");
  const zoomKind: "image" | "text" | null = isMedia
    ? "image"
    : isText
      ? "text"
      : null;

  const zoomLabel =
    zoomKind === "image"
      ? imageZoom === null
        ? "Fit"
        : !stepped && imageZoom === 1
          ? "Original"
          : `${Math.round(imageZoom * 100)}%`
      : `${Math.round(textZoom * 100)}%`;

  // Leaving fit lands on a whole stop: in at 100%, out at 50%.
  const stepImage = (dir: 1 | -1) => {
    setStepped(true);
    setImageZoom((z) =>
      z === null ? (dir === 1 ? 1 : 0.5) : stepZoom(ZOOM_STEPS, z, dir),
    );
  };

  return {
    isMedia,
    paths,
    hasAlt: isText,
    alt,
    toggleAlt: () => setAlt((v) => !v),
    zoomKind,
    zoomLabel,
    atDefault: zoomKind === "image" ? imageZoom === null : textZoom === 1,
    zoomIn: () =>
      zoomKind === "image"
        ? stepImage(1)
        : setTextZoom((z) => stepZoom(TEXT_ZOOM_STEPS, z, 1)),
    zoomOut: () =>
      zoomKind === "image"
        ? stepImage(-1)
        : setTextZoom((z) => stepZoom(TEXT_ZOOM_STEPS, z, -1)),
    zoomReset: () =>
      zoomKind === "image" ? setImageZoom(null) : setTextZoom(1),
    zoomToggle: () => {
      if (zoomKind === "image") {
        setStepped(false);
        setImageZoom((z) => (z === null ? 1 : null));
      } else {
        setTextZoom(1);
      }
    },
    toggleTooltip:
      zoomKind !== "image"
        ? "Reset to 100%"
        : imageZoom === null
          ? "Show at original size"
          : "Fit to window",
    imageZoom,
    setImageZoom: (zoom) => {
      setStepped(true);
      setImageZoom(zoom);
    },
    textZoom,
  };
}

/** How you are looking at the entry, as one joined group. */
export const EntryViewControls: React.FC<{ entry: ClipboardEntry; view: EntryView }> = ({
  entry,
  view,
}) => {
  if (!view.zoomKind) return null;
  const html = entry.type === "html";
  return (
    <JoinedButtons label="View">
      {view.hasAlt && (
        <Button
          size="regular"
          onClick={view.toggleAlt}
          aria-pressed={view.alt}
          aria-label={html ? "Source" : "No wrap"}
          data-tooltip={html ? "Show its HTML" : "Keep long lines on one line"}
          data-tooltip-pos="below"
        >
          {html ? <CodeIcon /> : <WrapTextIcon />}
          <span className="vt-word vt-word--wide">{html ? "Source" : "No wrap"}</span>
        </Button>
      )}
      <ToolbarZoom
        label={view.zoomLabel}
        atDefault={view.atDefault}
        resetTooltip={view.toggleTooltip}
        onIn={view.zoomIn}
        onOut={view.zoomOut}
        onReset={view.zoomToggle}
      />
    </JoinedButtons>
  );
};

/** The page: the entry itself, at the chosen view and size. */
export const EntryBody: React.FC<{
  entry: ClipboardEntry;
  view: EntryView;
  /** The name of a secret, where it can be changed. */
  secretName?: React.ReactNode;
}> = ({ entry, view, secretName }) => (
  <div className={`cv-scroll${view.isMedia ? " cv-scroll--media" : ""}`}>
    {entry.secret && (
      <div className="cv-secret">
        {secretName ?? <p className="cv-secret-title">{secretTitle(entry)}</p>}
        <SecretContent entry={entry} variant="full" />
      </div>
    )}
    {entry.type === "text" && !entry.secret && (
      <TextBody content={entry.content} wrap={!view.alt} scale={view.textZoom} />
    )}
    {entry.type === "html" && !entry.secret && (
      <HtmlBody
        content={entry.content}
        source={view.alt}
        scale={view.textZoom}
      />
    )}
    {entry.type === "image" && (
      <ZoomImage
        src={resolveImageSrc(entry.content, convertFileSrc)}
        alt={imageDisplayName(entry)}
        zoom={view.imageZoom}
        onZoom={view.setImageZoom}
      />
    )}
    {entry.type === "file" && (
      <FileBody
        paths={view.paths}
        zoom={view.imageZoom}
        onZoom={view.setImageZoom}
      />
    )}
  </div>
);

/**
 * Escape closes, Ctrl+C copies the whole entry, Ctrl +/-/0 zoom it.
 *
 * The webview's own zoom would scale the whole window, chrome and all; these
 * scale the entry, which is what somebody pressing Ctrl and plus on a reading
 * screen is asking for. Ctrl+C only takes the entry when nothing is selected,
 * or highlighting a few words to quote would put the whole thing on the
 * clipboard instead.
 *
 * `blocked` is for a menu that has its own Escape: without it one Escape would
 * close the menu and the whole panel, taking the screen away when the user only
 * meant to dismiss the menu.
 */
export function useEntryViewKeys(opts: {
  view: EntryView;
  onClose: () => void;
  onCopy: () => void;
  blocked?: boolean;
}) {
  // Read through a ref so neither the menu nor a zoom step tears down and
  // rebuilds the listener.
  const ref = useRef(opts);
  ref.current = opts;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { view, onClose, onCopy, blocked } = ref.current;
      if (blocked) return;
      if (e.key === "Escape") {
        // A list over the panel has used it up (ToolbarPopover.tsx).
        if (e.defaultPrevented) return;
        e.preventDefault();
        onClose();
        return;
      }
      if (!(e.ctrlKey || e.metaKey)) return;
      if (e.key.toLowerCase() === "c") {
        if (window.getSelection()?.toString()) return;
        onCopy();
        return;
      }
      if (!view.zoomKind) return;
      if (e.key === "+" || e.key === "=") {
        e.preventDefault();
        view.zoomIn();
      } else if (e.key === "-" || e.key === "_") {
        e.preventDefault();
        view.zoomOut();
      } else if (e.key === "0") {
        e.preventDefault();
        view.zoomReset();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/** A copy button's "Copied" flash, shared so the panels agree on how long it
 *  lasts. */
export function useCopyFlash(onCopy: () => void, ms = 1600) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const fire = useCallback(() => {
    onCopy();
    if (timer.current) clearTimeout(timer.current);
    setCopied(true);
    timer.current = setTimeout(() => setCopied(false), ms);
  }, [onCopy, ms]);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );
  return { copied, fire };
}
