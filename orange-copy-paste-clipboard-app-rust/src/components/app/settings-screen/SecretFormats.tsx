import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ChevronDownIcon, CloseIcon } from "../../icons";
import { useKept } from "../../../kept";
import { Button, IconButton } from "../../../design/Button";
import { Checkbox, TextField } from "../../../design/Fields";
import { ToggleRow } from "../../../design/Rows";
import { readSecretFormats } from "./settingReads";
import "./secretFormats.css";

/* The secrets and keys the app knows by how they start. A copied one is kept as a
 * secret, and shows its name in place of its text. Rust owns the list and the matching (`clipboard/secret.rs`); this only edits the
 * setting through `secret_formats_set`, which checks every field and says why it
 * refused. */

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
  /** Detection is switched off. */
  off: boolean;
  builtin: BuiltinFormat[];
  custom: CustomFormat[];
}

/** How many built-in ones show before "Show more". */
const PREVIEWS = 5;

/** The ones that show then: one for each service, as some have several. */
function previews(builtin: BuiltinFormat[]): BuiltinFormat[] {
  const services = new Set<string>();
  return builtin
    .filter((b) => {
      const service = b.name.split(" ")[0];
      if (!b.enabled || services.has(service)) return false;
      services.add(service);
      return true;
    })
    .slice(0, PREVIEWS);
}

const errText = (e: unknown) =>
  typeof e === "string" ? e : "Your changes could not be saved. Try again.";

export const SecretFormatsRow: React.FC<{
  /** Whether the list differs from the built-in defaults, for the section's
   *  changed mark in the Settings nav. */
  onChanged?: (changed: boolean) => void;
}> = ({ onChanged }) => {
  const [view, setView] = useKept<FormatsView | null>("local:secret_formats", null);
  const [prefix, setPrefix] = useState("");
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [all, setAll] = useState(false);

  useEffect(() => {
    void readSecretFormats();
    // The list can also change from another device, through settings sync.
    const un = listen("clipboard:secret-formats-changed", () => void readSecretFormats());
    return () => {
      void un.then((f) => f());
    };
  }, []);

  const changed =
    !!view && (view.off || view.custom.length > 0 || view.builtin.some((b) => !b.enabled));
  useEffect(() => onChanged?.(changed), [changed, onChanged]);

  if (!view) return null;

  const disabled = view.builtin.filter((b) => !b.enabled).map((b) => b.prefix);
  const shown = previews(view.builtin);

  const save = async (custom: CustomFormat[], disabled: string[], off = view.off) => {
    try {
      setView(await invoke<FormatsView>("secret_formats_set", { custom, disabled, off }));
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

  // The list folds away while the switch is off, so then it stands under the row.
  const warning = error && <p className="ui-row-desc ui-row-desc--warn">{error}</p>;

  return (
    <>
      <ToggleRow
        label="Detect secrets and keys automatically"
        desc="Keeps a copied key as a secret, hidden, and names it by how it starts."
        synced
        active={!view.off}
        defaultActive={changed ? view.off : !view.off}
        onToggle={() => void save(view.custom, disabled, !view.off)}
      >
        <div className="sf-fold">
          <div className="sf-list">
            <ul className={all ? "sf-all" : undefined}>
              {view.custom.map((f, i) => (
                <li key={f.prefix} className="sf-item">
                  <span className="sf-name">{f.name}</span>
                  <code className="sf-prefix">{f.prefix}</code>
                  <IconButton
                    label={`Remove ${f.prefix}`}
                    data-tooltip-pos="left"
                    onClick={() => remove(i)}
                  >
                    <CloseIcon />
                  </IconButton>
                </li>
              ))}
              {!all &&
                shown.map((b) => (
                  <li key={b.prefix} className="sf-item">
                    <span className="sf-name">{b.name}</span>
                    <code className="sf-prefix">{b.prefix}</code>
                  </li>
                ))}
              {all &&
                view.builtin.map((b) => (
                  <li key={b.prefix}>
                    <label className="sf-item sf-item--builtin">
                      <Checkbox
                        checked={b.enabled}
                        onChange={() => toggle(b)}
                        aria-label={`${b.name} (${b.prefix})`}
                      />
                      <span className="sf-name">{b.name}</span>
                      <code className="sf-prefix">{b.prefix}</code>
                    </label>
                  </li>
                ))}
            </ul>
            <button
              type="button"
              className={`sf-item sf-more${all ? " open" : ""}`}
              aria-expanded={all}
              onClick={() => setAll((a) => !a)}
            >
              {all ? "Show less" : `Show ${view.builtin.length - shown.length} more`}
              <ChevronDownIcon size="regular" />
            </button>
          </div>

          <form className="sf-add" onSubmit={add}>
            <TextField
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Name, such as OpenAI key"
              aria-label="Name"
              autoComplete="off"
            />
            <TextField
              mono
              className="sf-field--prefix"
              value={prefix}
              onChange={(e) => setPrefix(e.target.value)}
              placeholder="Starts with"
              aria-label="Starts with"
              spellCheck={false}
              autoComplete="off"
            />
            <Button type="submit">Add</Button>
          </form>
          {!view.off && warning}
        </div>
      </ToggleRow>
      {view.off && warning}
    </>
  );
};

export default SecretFormatsRow;
