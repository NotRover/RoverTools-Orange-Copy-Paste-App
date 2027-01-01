import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { isMac } from "../../../platform";
import { EditIcon } from "../../icons";

/** `KeyboardEvent.code` values that are only a modifier. */
const MODIFIER_CODES = new Set([
  "ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
  "AltLeft", "AltRight", "MetaLeft", "MetaRight", "OSLeft", "OSRight",
]);

/** The held modifiers as labels, in the order Rust labels a shortcut. */
function heldLabels(e: KeyboardEvent): string[] {
  const out: string[] = [];
  if (isMac) {
    if (e.metaKey) out.push("Cmd");
    if (e.ctrlKey) out.push("Ctrl");
    if (e.altKey) out.push("Option");
  } else {
    if (e.ctrlKey) out.push("Ctrl");
    if (e.metaKey) out.push("Win");
    if (e.altKey) out.push("Alt");
  }
  if (e.shiftKey) out.push("Shift");
  return out;
}

/** The combo as an accelerator Rust parses, such as `Control+Shift+KeyK`. */
function accelerator(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Control");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(e.code);
  return parts.join("+");
}

/**
 * A shortcut shown as keys. Clicking it records the next combo pressed; Esc
 * or clicking away cancels. While recording, both global shortcuts are
 * released, since the OS takes a registered combo before this window sees it.
 */
const ShortcutRecorder: React.FC<{
  keys: string[];
  disabled?: boolean;
  /** Save the recorded accelerator; rejects with the message to show. */
  onRecord: (accelerator: string) => Promise<void>;
}> = ({ keys, disabled, onRecord }) => {
  const [recording, setRecording] = useState(false);
  const [held, setHeld] = useState<string[]>([]);
  const btnRef = useRef<HTMLButtonElement>(null);
  const onRecordRef = useRef(onRecord);
  onRecordRef.current = onRecord;

  useEffect(() => {
    if (!recording) return;
    void invoke("hotkeys_pause", { paused: true }).catch(() => {});
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      setRecording(false);
      setHeld([]);
    };
    const resume = () => void invoke("hotkeys_pause", { paused: false }).catch(() => {});

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (done) return;
      if (MODIFIER_CODES.has(e.code)) {
        setHeld(heldLabels(e));
        return;
      }
      const bare = !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
      if (bare && e.code === "Escape") {
        finish();
        resume();
        return;
      }
      finish();
      // Setting a shortcut ends the pause; a refused one leaves it, so the
      // resume always follows.
      void onRecordRef.current(accelerator(e)).finally(resume);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (!done) setHeld(heldLabels(e));
    };
    const cancel = () => {
      if (done) return;
      finish();
      resume();
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!btnRef.current?.contains(e.target as Node)) cancel();
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", cancel);
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", cancel);
      window.removeEventListener("pointerdown", onPointerDown, true);
      // Leaving the screen mid-recording must not leave the shortcuts off.
      if (!done) resume();
    };
  }, [recording]);

  const shown = recording ? held : keys;
  return (
    <button
      ref={btnRef}
      type="button"
      className={`set-shortcut${recording ? " recording" : ""}`}
      onClick={() => setRecording((r) => !r)}
      disabled={disabled}
      aria-label={recording ? "Press the new shortcut, or Esc to cancel" : `Change shortcut, now ${keys.join("+")}`}
    >
      {shown.map((k) => (
        <kbd key={k} className="set-shortcut-key">{k}</kbd>
      ))}
      {recording ? (
        <span className="set-shortcut-prompt">{held.length ? "..." : "Press your keys"}</span>
      ) : (
        <span className="set-shortcut-change">
          <EditIcon size="regular" />
          Change
        </span>
      )}
    </button>
  );
};

export default ShortcutRecorder;
