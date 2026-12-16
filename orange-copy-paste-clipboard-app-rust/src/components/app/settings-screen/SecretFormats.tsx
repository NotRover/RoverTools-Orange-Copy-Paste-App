import React, { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { IconCheck, IconChevronRight, IconX } from "@tabler/icons-react";
import { ChangedMark } from "./ChangedMark";
import "./secretFormats.css";

/* The token formats a secret is labelled by. Rust owns the list and the
 * matching (`clipboard/secret.rs`); this only edits the setting through
 * `secret_formats_set`, which checks every field and says why it refused. */

interface CustomFormat {
  prefix: string;
  name: string;
}

interface BuiltinFormat {
  prefix: string;
  name: string;
  enabled: boolean;
}

interface FormatsView {
  builtin: BuiltinFormat[];
  custom: CustomFormat[];
}

const errText = (e: unknown) =>
  typeof e === "string" ? e : "Your formats could not be saved. Try again.";

export const SecretFormatsRow: React.FC<{
  /** Whether the list differs from the built-in defaults, for the section's
   *  changed mark in the Settings nav. */
  onChanged?: (changed: boolean) => void;
}> = ({ onChanged }) => {
  const [view, setView] = useState<FormatsView | null>(null);
  const [prefix, setPrefix] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [showBuiltin, setShowBuiltin] = useState(false);

  const reload = useCallback(() => {
    invoke<FormatsView>("secret_formats_get")
      .then(setView)
      .catch(() => {});
  }, []);

  useEffect(() => {
    reload();
    // The list can also change from another device, through settings sync.
    const un = listen("clipboard:secret-formats-changed", reload);
    return () => {
      void un.then((f) => f());
    };
  }, [reload]);

  const changed =
    !!view && (view.custom.length > 0 || view.builtin.some((b) => !b.enabled));
  useEffect(() => onChanged?.(changed), [changed, onChanged]);

  if (!view) return null;

  const disabled = view.builtin.filter((b) => !b.enabled).map((b) => b.prefix);
  const onCount = view.builtin.length - disabled.length;

  const save = async (custom: CustomFormat[], off: string[]) => {
    try {
      setView(await invoke<FormatsView>("secret_formats_set", { custom, disabled: off }));
      setError(null);
      return true;
    } catch (e) {
      setError(errText(e));
      return false;
    }
  };

  const add = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!prefix.trim() && !name.trim()) return;
    if (await save([...view.custom, { prefix, name }], disabled)) {
      setPrefix("");
      setName("");
    }
  };

  const remove = (i: number) =>
    void save(
      view.custom.filter((_, j) => j !== i),
      disabled,
    );

  const toggle = (b: BuiltinFormat) =>
    void save(
      view.custom,
      b.enabled ? [...disabled, b.prefix] : disabled.filter((p) => p !== b.prefix),
    );

  return (
    <div className="set-row set-row--stack">
      <div className="set-row-header">
        <div className="set-row-info">
          <span className="set-row-label">
            Token formats
            <ChangedMark show={changed} />
          </span>
          <span className="set-row-desc">
            A secret that starts with one of these prefixes shows what kind of
            token it is and its last 4 characters. Syncs to your other devices.
          </span>
        </div>
      </div>

      <div className="sf-body">
        {view.custom.length > 0 && (
          <ul className="sf-list">
            {view.custom.map((f, i) => (
              <li key={f.prefix} className="sf-item">
                <code className="sf-prefix">{f.prefix}</code>
                <span className="sf-name">{f.name}</span>
                <button
                  type="button"
                  className="sf-remove"
                  aria-label={`Remove ${f.prefix}`}
                  data-tooltip="Remove"
                  data-tooltip-pos="left"
                  onClick={() => remove(i)}
                >
                  <IconX size={13} />
                </button>
              </li>
            ))}
          </ul>
        )}

        <form className="sf-add" onSubmit={add}>
          <input
            className="sf-input sf-input--prefix"
            value={prefix}
            onChange={(e) => setPrefix(e.target.value)}
            placeholder="sk-"
            aria-label="Prefix"
            spellCheck={false}
            autoComplete="off"
          />
          <input
            className="sf-input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="OpenAI key"
            aria-label="Name"
            autoComplete="off"
          />
          <button type="submit" className="settings-action-btn">
            Add
          </button>
        </form>
        {error && <span className="set-row-desc set-row-desc--warn">{error}</span>}

        <button
          type="button"
          className={`sf-disclosure${showBuiltin ? " open" : ""}`}
          aria-expanded={showBuiltin}
          onClick={() => setShowBuiltin((o) => !o)}
        >
          <IconChevronRight size={13} />
          Built-in formats ({onCount} of {view.builtin.length} on)
        </button>
        {showBuiltin && (
          <ul className="sf-list sf-list--builtin">
            {view.builtin.map((b) => (
              <li key={b.prefix}>
                <label className="sf-item sf-item--builtin" onClick={() => toggle(b)}>
                  <span
                    className={`settings-checkbox${b.enabled ? " checked" : ""}`}
                    role="checkbox"
                    aria-checked={b.enabled}
                    aria-label={`${b.name} (${b.prefix})`}
                    tabIndex={0}
                    onKeyDown={(e) => {
                      if (e.key === " " || e.key === "Enter") {
                        e.preventDefault();
                        toggle(b);
                      }
                    }}
                  >
                    {b.enabled && <IconCheck size={9} />}
                  </span>
                  <code className="sf-prefix">{b.prefix}</code>
                  <span className="sf-name">{b.name}</span>
                </label>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
};

export default SecretFormatsRow;
