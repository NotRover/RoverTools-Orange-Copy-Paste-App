import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppTheme, Reminder } from "../../types";
import { readTheme } from "../../types";
import { formatWhen, MAX_NOTE, shortLink, timeChoices } from "../../reminders";
import { userError } from "../../userError";
import { installWebviewGuards } from "../../webview-guards";
import WhenPicker from "../common/WhenPicker";
import { AlarmIcon, CheckIcon, CloseIcon, OpenLinkIcon } from "../icons";
import "../../design/tokens.css";
import { Button, IconButton } from "../../design/Button";
import { IconTile } from "../../design/Rows";
import "../popup-parts/popupWindow.css";
import "../popup-parts/popupParts.css";
import "../common/stickyNote.css";
import "./linkPopup.css";

/** `PopupContent` in `reminders/mod.rs`. */
type Content =
  | { mode: "offer"; url: string; site: string }
  | { mode: "due"; reminder: Reminder };

/** How long an offer nobody touches stays up, and how long "saved" shows. */
const OFFER_MS = 6_000;
const SAVED_MS = 1_800;
/** The padding of the page, above and below the popup. */
const FRAME = 12;

const close = () => void invoke("close_link_popup").catch(console.error);

const tomorrow = () => timeChoices().find((c) => c.key === "tomorrow")!.at;

/** The link was just copied: offer to come back to it. */
const Offer: React.FC<{ url: string; onSaved: (at: number) => void }> = ({ url, onSaved }) => {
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
    <>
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
        <Button onClick={close}>Not now</Button>
        <Button kind="primary" disabled={at === null || busy} onClick={save}>
          Set reminder
        </Button>
      </div>
    </>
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
    <>
      {reminder.note && <p className="sticky">{reminder.note}</p>}
      {later && <WhenPicker value={at} onChange={setAt} />}
      {error && <p className="lp-error" role="alert">{error}</p>}
      {later ? (
        <div className="lp-actions">
          <Button onClick={() => setLater(false)}>Back</Button>
          <Button
            kind="primary"
            disabled={at === null}
            onClick={async () => {
              if (at !== null && (await answer("reminder_update", { dueAt: at }))) onSaved(at);
            }}
          >
            Set reminder
          </Button>
        </div>
      ) : (
        <div className="lp-actions">
          <Button onClick={() => setLater(true)}>Remind me later</Button>
          <Button
            onClick={async () => {
              if (await answer("reminder_finish")) close();
            }}
          >
            Done
          </Button>
          <Button
            kind="primary"
            onClick={async () => {
              if (await answer("reminder_open")) close();
            }}
          >
            <OpenLinkIcon />
            Open link
          </Button>
        </div>
      )}
    </>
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
  const leaving = offer && !hovered && !touched && savedAt === null;
  useEffect(() => {
    if (!shown) return;
    const ms = savedAt !== null ? SAVED_MS : leaving ? OFFER_MS : null;
    if (ms === null) return;
    const timer = setTimeout(close, ms);
    return () => clearTimeout(timer);
  }, [shown, leaving, savedAt]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  // On the page, so the controls and the tooltip have it too.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  if (!shown) return null;
  const { content } = shown;
  const link = content.mode === "offer" ? content : content.reminder;
  const saved = savedAt !== null;
  const title = saved
    ? `Reminder set: ${formatWhen(savedAt)}`
    : content.mode === "offer"
      ? "Come back to this link later?"
      : "Time to open this link";
  const touch = () => setTouched(true);

  return (
    <div
      ref={cardRef}
      key={shown.n}
      className="pop lp"
      role="dialog"
      aria-labelledby="lp-title"
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onPointerDown={touch}
      onKeyDown={touch}
    >
      <div className="lp-head">
        <IconTile on>{saved ? <CheckIcon size="large" /> : <AlarmIcon size="large" />}</IconTile>
        <div className="lp-words">
          <p id="lp-title" className="pop-name" role={saved ? "status" : undefined}>
            {title}
          </p>
          <p className="lp-link">
            {link.site === shortLink(link.url) ? link.site : `${link.site} - ${shortLink(link.url)}`}
          </p>
        </div>
        <IconButton label="Close" onClick={close}>
          <CloseIcon />
        </IconButton>
      </div>
      {saved ? null : content.mode === "offer" ? (
        <Offer url={content.url} onSaved={setSavedAt} />
      ) : (
        <Due reminder={content.reminder} onSaved={setSavedAt} />
      )}
      {leaving && <span className="lp-time" style={{ animationDuration: `${OFFER_MS}ms` }} aria-hidden="true" />}
    </div>
  );
};

installWebviewGuards();

ReactDOM.createRoot(document.getElementById("root")!).render(<LinkPopup />);
