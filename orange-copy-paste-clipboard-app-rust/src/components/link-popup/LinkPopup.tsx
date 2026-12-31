import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { IconAlarm } from "@tabler/icons-react";
import type { AppTheme, Reminder } from "../../types";
import { readTheme } from "../../types";
import { formatWhen, MAX_NOTE, shortLink, timeChoices } from "../../reminders";
import { userError } from "../../userError";
import { installWebviewGuards } from "../../webview-guards";
import WhenPicker from "../common/WhenPicker";
import { CloseIcon } from "../icons";
import "../common/stickyNote.css";
import "./linkPopup.css";

/** `PopupContent` in `reminders/mod.rs`. */
type Content =
  | { mode: "offer"; url: string; site: string }
  | { mode: "due"; reminder: Reminder };

/** How long an offer nobody touches stays up, and how long "saved" shows. */
const OFFER_MS = 10_000;
const SAVED_MS = 1_800;
/** The body's padding, above and below the card. */
const FRAME = 12;

const close = () => void invoke("close_link_popup").catch(console.error);

const tomorrow = () => timeChoices().find((c) => c.key === "tomorrow")!.at;

/** The link was just copied: offer to come back to it. */
const Offer: React.FC<{ url: string; site: string; onTouch: () => void; onSaved: (at: number) => void }> = ({
  url,
  site,
  onTouch,
  onSaved,
}) => {
  const [note, setNote] = useState("");
  const [at, setAt] = useState<number | null>(tomorrow);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (at === null || busy) return;
    setBusy(true);
    try {
      await invoke("reminder_create", { url, note, dueAt: at });
      onSaved(at);
    } catch (e) {
      setError(userError(e, "The reminder was not saved. Try again."));
      setBusy(false);
    }
  };

  return (
    <div className="lp-body" onPointerDown={onTouch} onKeyDown={onTouch}>
      <p className="lp-lead">Come back to this {site} link later?</p>
      <p className="lp-link">{shortLink(url)}</p>
      <textarea
        className="sticky"
        value={note}
        maxLength={MAX_NOTE}
        placeholder="Add a note, for example: pasta recipe to try"
        aria-label="Note"
        onChange={(e) => setNote(e.target.value)}
      />
      <WhenPicker value={at} onChange={setAt} />
      {error && <p className="lp-error" role="alert">{error}</p>}
      <div className="lp-actions">
        <button type="button" className="lp-btn" onClick={close}>
          Not now
        </button>
        <button type="button" className="lp-btn lp-btn--primary" disabled={at === null || busy} onClick={save}>
          Set reminder
        </button>
      </div>
    </div>
  );
};

/** A reminder's time has come. */
const Due: React.FC<{ reminder: Reminder; onSaved: (at: number) => void }> = ({ reminder, onSaved }) => {
  const [later, setLater] = useState(false);
  const [at, setAt] = useState<number | null>(tomorrow);
  const [error, setError] = useState<string | null>(null);

  const answer = async (command: string, args: Record<string, unknown> = {}) => {
    try {
      await invoke(command, { id: reminder.id, ...args });
      return true;
    } catch (e) {
      setError(userError(e, "That did not go through. Try again."));
      return false;
    }
  };

  return (
    <div className="lp-body">
      {reminder.note && <p className="sticky">{reminder.note}</p>}
      <p className="lp-link">{shortLink(reminder.url)}</p>
      {later && <WhenPicker value={at} onChange={setAt} />}
      {error && <p className="lp-error" role="alert">{error}</p>}
      {later ? (
        <div className="lp-actions">
          <button type="button" className="lp-btn" onClick={() => setLater(false)}>
            Back
          </button>
          <button
            type="button"
            className="lp-btn lp-btn--primary"
            disabled={at === null}
            onClick={async () => {
              if (at !== null && (await answer("reminder_update", { dueAt: at }))) onSaved(at);
            }}
          >
            Set reminder
          </button>
        </div>
      ) : (
        <div className="lp-actions">
          <button type="button" className="lp-btn" onClick={() => setLater(true)}>
            Remind me later
          </button>
          <button
            type="button"
            className="lp-btn"
            onClick={async () => {
              if (await answer("reminder_finish")) close();
            }}
          >
            Done
          </button>
          <button
            type="button"
            className="lp-btn lp-btn--primary"
            onClick={async () => {
              if (await answer("reminder_open")) close();
            }}
          >
            Open link
          </button>
        </div>
      )}
    </div>
  );
};

const LinkPopup: React.FC = () => {
  // `n` tells two of the same apart, so each opens with an empty form.
  const [shown, setShown] = useState<{ n: number; content: Content } | null>(null);
  const [savedAt, setSavedAt] = useState<number | null>(null);
  const [theme, setTheme] = useState<AppTheme>(readTheme);
  const [hovered, setHovered] = useState(false);
  const [touched, setTouched] = useState(false);
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const read = () => {
      invoke<Content | null>("link_popup_content")
        .then((content) => {
          if (cancelled || !content) return;
          setTheme(readTheme());
          setSavedAt(null);
          setHovered(false);
          setTouched(false);
          setShown((prev) => ({ n: (prev?.n ?? 0) + 1, content }));
        })
        .catch(console.error);
    };
    listen("reminders:popup", read).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
      // One could have been raised before this window was listening.
      read();
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // The window follows the card's height, and the first call for a new card is
  // what shows it. That one cannot wait for the observer, which does not run
  // while the window is hidden; the observer sees what grows inside the card.
  useLayoutEffect(() => {
    const card = cardRef.current;
    if (!shown || !card) return;
    let last = 0;
    const present = () => {
      const height = card.offsetHeight + FRAME;
      if (height === last) return;
      last = height;
      invoke("present_link_popup", { height }).catch(console.error);
    };
    present();
    const observer = new ResizeObserver(present);
    observer.observe(card);
    return () => observer.disconnect();
  }, [shown]);

  const offer = shown?.content.mode === "offer";
  useEffect(() => {
    if (!shown) return;
    const ms = savedAt !== null ? SAVED_MS : offer && !hovered && !touched ? OFFER_MS : null;
    if (ms === null) return;
    const timer = setTimeout(close, ms);
    return () => clearTimeout(timer);
  }, [shown, offer, hovered, touched, savedAt]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const onTouch = useCallback(() => setTouched(true), []);

  if (!shown) return null;
  const { content } = shown;
  const title = content.mode === "offer" ? `${content.site} link copied` : `Reminder: ${content.reminder.site} link`;

  return (
    <div
      ref={cardRef}
      key={shown.n}
      className="lp-card"
      data-theme={theme}
      role="dialog"
      aria-labelledby="lp-title"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
    >
      <div className="lp-head">
        <IconAlarm size={15} />
        <span id="lp-title" className="lp-title">
          {title}
        </span>
        <button type="button" className="lp-close" onClick={close} aria-label="Close">
          <CloseIcon />
        </button>
      </div>
      {savedAt !== null ? (
        <p className="lp-saved" role="status">
          Reminder set: {formatWhen(savedAt)}
        </p>
      ) : content.mode === "offer" ? (
        <Offer url={content.url} site={content.site} onTouch={onTouch} onSaved={setSavedAt} />
      ) : (
        <Due reminder={content.reminder} onSaved={setSavedAt} />
      )}
    </div>
  );
};

installWebviewGuards();

ReactDOM.createRoot(document.getElementById("root")!).render(<LinkPopup />);
