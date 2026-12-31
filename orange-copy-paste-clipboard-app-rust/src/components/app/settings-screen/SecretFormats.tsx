import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { CheckIcon, ChevronRightIcon, CloseIcon, EditIcon } from "../../icons";
import { useKept } from "../../../kept";
import { Button, IconButton } from "../../../design/Button";
import { Checkbox, TextField } from "../../../design/Fields";
import { RowInfo } from "../../../design/Rows";
import { readSecretFormats } from "./settingReads";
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

/** How many formats the closed row shows. */
const PREVIEWS = 5;

/** The formats the closed row shows: the user's own, then one for each service
 *  in the built-in list, which has several for some of them. */
function previews(view: FormatsView): CustomFormat[] {
  const services = new Set<string>();
  const builtin = view.builtin.filter((b) => {
    const service = b.name.split(" ")[0];
    if (!b.enabled || services.has(service)) return false;
    services.add(service);
    return true;
  });
  return [...view.custom, ...builtin].slice(0, PREVIEWS);
}

const errText = (e: unknown) =>
  typeof e === "string" ? e : "Your formats could not be saved. Try again.";

export const SecretFormatsRow: React.FC<{
  /** Whether the list differs from the built-in defaults, for the section's
   *  changed mark in the Settings nav. */
  onChanged?: (changed: boolean) => void;
}> = ({ onChanged }) => {
  const [view, setView] = useKept<FormatsView | null>("local:secret_formats", null);
  const [prefix, setPrefix] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState(false);
  const [showBuiltin, setShowBuiltin] = useState(false);

  useEffect(() => {
    void readSecretFormats();
    // The list can also change from another device, through settings sync.
    const un = listen("clipboard:secret-formats-changed", () => void readSecretFormats());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const changed =
    !!view && (view.custom.length > 0 || view.builtin.some((b) => !b.enabled));
  useEffect(() => onChanged?.(changed), [changed, onChanged]);

  if (!view) return null;

  const disabled = view.builtin.filter((b) => !b.enabled).map((b) => b.prefix);
  const onCount = view.builtin.length - disabled.length;
  const shown = previews(view);
  const more = view.custom.length + onCount - shown.length;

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
    <div className="ui-row ui-row--stack">
      <div className="ui-row-header">
        <RowInfo
          label="Token formats"
          desc="Names a secret by how it starts, such as sk-. Syncs to your devices."
          changed={changed}
        />
        <Button
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          {open ? <CheckIcon /> : <EditIcon />}
          {open ? "Done" : "Edit"}
        </Button>
      </div>

      {!open && (shown.length > 0 || more > 0) && (
        <ul className="sf-list sf-list--preview">
          {shown.map((f) => (
            <li key={f.prefix} className="sf-item">
              <code className="sf-prefix">{f.prefix}</code>
              <span className="sf-name">{f.name}</span>
            </li>
          ))}
          {more > 0 && (
            <li>
              <button
                type="button"
                className="sf-item sf-more"
                onClick={() => {
                  setOpen(true);
                  setShowBuiltin(true);
                }}
              >
                Show {more} more
                <ChevronRightIcon size="regular" />
              </button>
            </li>
          )}
        </ul>
      )}

      {open && (
        <div className="sf-body">
          {view.custom.length > 0 && (
            <ul className="sf-list">
              {view.custom.map((f, i) => (
                <li key={f.prefix} className="sf-item">
                  <code className="sf-prefix">{f.prefix}</code>
                  <span className="sf-name">{f.name}</span>
                  <IconButton
                    label={`Remove ${f.prefix}`}
                    data-tooltip-pos="left"
                    onClick={() => remove(i)}
                  >
                    <CloseIcon />
                  </IconButton>
                </li>
              ))}
            </ul>
          )}

          <form className="sf-add" onSubmit={add}>
            <TextField
              mono
              className="sf-field--prefix"
              value={prefix}
              onChange={(e) => setPrefix(e.target.value)}
              placeholder="sk-"
              aria-label="Prefix"
              spellCheck={false}
              autoComplete="off"
            />
            <TextField
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="OpenAI key"
              aria-label="Name"
              autoComplete="off"
            />
            <Button type="submit">
              Add
            </Button>
          </form>
          {error && <span className="ui-row-desc ui-row-desc--warn">{error}</span>}

          <button
            type="button"
            className={`sf-disclosure${showBuiltin ? " open" : ""}`}
            aria-expanded={showBuiltin}
            onClick={() => setShowBuiltin((o) => !o)}
          >
            <ChevronRightIcon size="regular" />
            Built-in formats ({onCount} of {view.builtin.length} on)
          </button>
          {showBuiltin && (
            <ul className="sf-list sf-list--builtin">
              {view.builtin.map((b) => (
                <li key={b.prefix}>
                  <label className="sf-item sf-item--builtin">
                    <Checkbox
                      checked={b.enabled}
                      onChange={() => toggle(b)}
                      aria-label={`${b.name} (${b.prefix})`}
                    />
                    <code className="sf-prefix">{b.prefix}</code>
                    <span className="sf-name">{b.name}</span>
                  </label>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  );
};

export default SecretFormatsRow;
