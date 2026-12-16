import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry, SecretHint } from "../../types";
import { KeyIcon } from "../icons";
import "./secretContent.css";

/* Secret entries. Rust sends a secret with empty `content` and a hint in its
 * place (see `clipboard/secret.rs`); the text is fetched with `entry_reveal`
 * only while the user is looking at it, and dropped again after. Copy and
 * paste go by id and never need it here. */

/** The reserved group that marks an entry as a secret. */
export const SECRET_GROUP = "Secret";

/** Hold the button this long and it peeks instead of toggling. */
const HOLD_MS = 220;

const MASK_DOTS = 8;

export const isSecret = (e: { secret?: SecretHint }): boolean => !!e.secret;

/** What a secret is called where its text would be: the user's label, else
 *  the token format, else just "Secret". */
export function secretTitle(e: ClipboardEntry): string {
  return e.label?.trim() || e.secret?.token || "Secret";
}

/** A fixed row of dots, so the mask says nothing about the length, with the
 *  public prefix and last four of a known token on either side. */
export const SecretMask: React.FC<{ hint?: SecretHint; dots?: number }> = ({
  hint,
  dots = MASK_DOTS,
}) => (
  <span className="secret-mask" aria-label="Hidden">
    {hint?.prefix && <span className="secret-mask-part">{hint.prefix}</span>}
    {Array.from({ length: dots }, (_, i) => (
      <span key={i} className="secret-dot" />
    ))}
    {hint?.tail && <span className="secret-mask-part">{hint.tail}</span>}
  </span>
);

export const SecretPill: React.FC = () => (
  <span className="type-pill type-pill--secret">
    <KeyIcon size={9} strokeWidth={2.4} />
    <span className="type-pill-label">Secret</span>
  </span>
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
 * text on a click and peeks while held. Clicks on it never reach the card
 * under it, so they do not copy.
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
  return (
    <div
      className={`secret-content secret-content--${variant}${shown ? " secret-content--shown" : ""}${className ? ` ${className}` : ""}`}
    >
      <div className="secret-body">
        {shown ? (
          <span className="secret-text">{text}</span>
        ) : (
          <SecretMask hint={entry.secret} />
        )}
      </div>
      <button
        type="button"
        className="secret-toggle"
        data-tooltip={shown ? undefined : "Hold to peek"}
        data-tooltip-pos="above"
        onPointerDown={onPointerDown}
        onPointerUp={onPointerUp}
        onPointerLeave={onPointerLeave}
        onClick={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
        onKeyDown={onKeyDown}
      >
        {shown ? "Hide" : "Show"}
      </button>
    </div>
  );
};
