import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry, SecretHint } from "../../types";
import { CardChip, TypeIcon } from "./EntryTypePill";
import { Button } from "../../design/Button";
import "./secretContent.css";

/* Secret entries. Rust sends a secret with empty `content` and a hint in its
 * place (see `clipboard/secret.rs`); the text is fetched with `entry_reveal`
 * only while the user is looking at it, and dropped again after. Copy and
 * paste go by id and never need it here. */

/** The reserved label that marks an entry as a secret. */
export const SECRET_LABEL = "Secret";

/** Hold the button this long and it peeks instead of toggling. Long enough
 *  that an unhurried click (often 200-300 ms) still counts as a click: a
 *  click read as a peek hid the text again on release. */
const HOLD_MS = 450;

/** Bar widths, in percent of the row. Picked by entry id, never by the
 *  text, so two secrets look different without either saying its length. */
const BAR_SETS: readonly (readonly number[])[] = [
  [92, 58],
  [78, 66],
  [86, 44],
  [70, 82],
];

function barsFor(seed?: string): readonly number[] {
  let h = 0;
  for (const c of seed ?? "") h = (h * 31 + c.charCodeAt(0)) | 0;
  return BAR_SETS[Math.abs(h) % BAR_SETS.length];
}

export const isSecret = (e: { secret?: SecretHint }): boolean => !!e.secret;

/** What a secret is called where its text would be: the user's label, else
 *  the token format, else just "Secret". */
export function secretTitle(e: ClipboardEntry): string {
  return e.name?.trim() || e.secret?.token || "Secret";
}

/** Where a secret's text would be: redaction bars that say nothing about
 *  its length, the first opened by a known token's public prefix and last
 *  four ("sk_test_...7Qr4"). `compact` is one bar, for a single-line row. */
export const SecretMask: React.FC<{ hint?: SecretHint; compact?: boolean; seed?: string }> = ({
  hint,
  compact = false,
  seed,
}) => {
  const label = hint?.tail ? `Hidden, ends in ${hint.tail}` : "Hidden";
  const ends = hint?.tail ? `${hint.prefix ?? ""}...${hint.tail}` : null;
  if (compact) {
    return (
      <span className="secret-mask secret-mask--compact" role="img" aria-label={label}>
        {ends && <span className="secret-ends">{ends}</span>}
        <span className="secret-bar" />
      </span>
    );
  }
  return (
    <span className="secret-mask" role="img" aria-label={label}>
      {barsFor(seed).map((w, i) => (
        <span key={i} className="secret-line">
          {i === 0 && ends && <span className="secret-ends">{ends}</span>}
          <span className="secret-bar" style={{ flexBasis: `${w}%` }} />
        </span>
      ))}
    </span>
  );
};

/**
 * A secret's title, renamed in place: double-click it, or open it from a
 * menu with `editing`. The field opens on the title as shown, selected, so
 * typing replaces it. Enter or leaving the field saves, Escape cancels, and
 * an empty name goes back to the token's kind (or "Secret").
 */
export const SecretTitle: React.FC<{
  entry: ClipboardEntry;
  className: string;
  editing: boolean;
  onEditingChange: (editing: boolean) => void;
}> = ({ entry, className, editing, onEditingChange }) => {
  // Enter saves and then the field blurs: save once.
  const done = useRef(false);
  useEffect(() => {
    if (editing) done.current = false;
  }, [editing]);

  const finish = (value: string | null) => {
    if (done.current) return;
    done.current = true;
    onEditingChange(false);
    // The field opens holding the title as shown, so saving it untouched (a
    // kind like "Stripe test key" included) changes nothing.
    if (value === null || value.trim() === secretTitle(entry)) return;
    invoke("entry_set_name", { id: entry.id, name: value }).catch((e) =>
      console.error("[secret] rename failed", e),
    );
  };

  const stop = (e: React.SyntheticEvent) => e.stopPropagation();

  if (!editing) {
    return (
      <p
        className={className}
        data-tooltip="Double-click to rename"
        data-tooltip-pos="top"
        onDoubleClick={(e) => {
          e.stopPropagation();
          onEditingChange(true);
        }}
      >
        {secretTitle(entry)}
      </p>
    );
  }
  return (
    <input
      className={`${className} secret-title-input`}
      defaultValue={secretTitle(entry)}
      placeholder={entry.secret?.token ?? "Secret"}
      aria-label="Name"
      maxLength={80}
      autoFocus
      spellCheck={false}
      autoComplete="off"
      onFocus={(e) => e.currentTarget.select()}
      onClick={stop}
      onDoubleClick={stop}
      onPointerDown={stop}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(e.currentTarget.value);
        else if (e.key === "Escape") finish(null);
      }}
      onBlur={(e) => finish(e.currentTarget.value)}
    />
  );
};

export const SecretPill: React.FC<{ opens?: boolean }> = ({ opens }) => (
  <CardChip className="type-pill type-pill--secret" opens={opens}>
    <TypeIcon type="secret" />
    <span className="type-pill-label">Secret</span>
  </CardChip>
);

/**
 * The reveal state for one secret: `show` until `hide`, and `peek` for a look
 * while a key or button is held. The text lives only in this state and goes
 * when it is hidden or the secret leaves the screen.
 */
export function useSecretReveal(id: string) {
  const [text, setText] = useState<string | null>(null);
  // A reveal asked for after a hide must not land late and show the text.
  const generation = useRef(0);

  const hide = useCallback(() => {
    generation.current++;
    setText(null);
  }, []);

  const show = useCallback(async () => {
    const gen = ++generation.current;
    try {
      const t = await invoke<string>("entry_reveal", { id });
      if (gen === generation.current) setText(t);
    } catch {
      /* gone from history: stays hidden */
    }
  }, [id]);

  // A different entry in the same slot starts hidden.
  useEffect(() => hide, [id, hide]);

  return { text, show, peek: show, hide };
}

interface SecretContentProps {
  entry: ClipboardEntry;
  /** `card` clamps the revealed text; `full` shows all of it (the viewer). */
  variant?: "card" | "full";
  className?: string;
  /** Held by the parent (the paste popup's Alt key): show the text while
   *  true, hide it when it goes false. */
  peek?: boolean;
}

/**
 * A secret's body: the mask, and a Show button that shows or hides the
 * text on a click and peeks while held. The mask does the same while the
 * text is hidden. Clicks on either never reach the card under it, so they
 * do not copy.
 */
export const SecretContent: React.FC<SecretContentProps> = ({
  entry,
  variant = "card",
  className,
  peek: peekHeld = false,
}) => {
  const { text, show, peek, hide } = useSecretReveal(entry.id);
  const holdTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const held = useRef(false);

  const clearHold = () => {
    if (holdTimer.current) clearTimeout(holdTimer.current);
    holdTimer.current = null;
  };

  const onPointerDown = (e: React.PointerEvent) => {
    e.stopPropagation();
    if (e.button !== 0) return;
    held.current = false;
    clearHold();
    holdTimer.current = setTimeout(() => {
      held.current = true;
      peek();
    }, HOLD_MS);
  };

  const onPointerUp = (e: React.PointerEvent) => {
    e.stopPropagation();
    clearHold();
    if (held.current) {
      held.current = false;
      hide();
      return;
    }
    if (text !== null) hide();
    else void show();
  };

  const onPointerLeave = () => {
    clearHold();
    if (held.current) {
      held.current = false;
      hide();
    }
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    e.stopPropagation();
    if (text !== null) hide();
    else void show();
  };

  useEffect(() => clearHold, []);

  useEffect(() => {
    if (peekHeld) peek();
    else hide();
  }, [peekHeld, peek, hide]);

  const shown = text !== null;
  // Hidden, the bars answer a click or a hold like the Show button does.
  // Keyboard users have the button; this is the larger pointer target.
  const pointer = {
    onPointerDown,
    onPointerUp,
    onPointerLeave,
    onClick: (e: React.MouseEvent) => e.stopPropagation(),
    onDoubleClick: (e: React.MouseEvent) => e.stopPropagation(),
  };
  return (
    <div
      className={`secret-content secret-content--${variant}${shown ? " secret-content--shown" : ""}${className ? ` ${className}` : ""}`}
    >
      <div
        className={`secret-body${shown ? "" : " secret-body--hidden"}`}
        {...(shown ? {} : pointer)}
      >
        {shown ? (
          <span className="secret-text">{text}</span>
        ) : (
          <SecretMask hint={entry.secret} seed={entry.id} />
        )}
      </div>
      <Button
        size="small"
        className="secret-toggle"
        data-tooltip={shown ? undefined : "Hold to peek"}
        data-tooltip-pos="above"
        {...pointer}
        onKeyDown={onKeyDown}
      >
        {shown ? "Hide" : "Show"}
      </Button>
    </div>
  );
};
