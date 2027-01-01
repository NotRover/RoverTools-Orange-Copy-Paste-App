import React, { useRef, useState } from "react";
import { useClickOutside } from "../hooks/useClickOutside";
import { ChevronDownIcon, CloseIcon, SearchIcon } from "../components/icons";
import { MenuItem, MenuTile } from "./Menu";
import "./controls.css";

/** A one-line text box. `mono` is for text that is copied exactly, such as a
 *  key or an address. `aria-invalid` turns its border red. */
export const TextField: React.FC<
  Omit<React.ComponentProps<"input">, "size"> & {
    mono?: boolean;
    size?: "small" | "regular" | "large";
  }
> = ({ mono = false, size = "large", className, ...rest }) => (
  <input
    className={`ui-field ui-field--${size}${mono ? " ui-field--mono" : ""}${className ? ` ${className}` : ""}`}
    {...rest}
  />
);

/** Filters what is under it while the user types. Escape and the cross empty it. */
export const SearchField: React.FC<{
  /** Says what is searched. */
  placeholder: string;
  value: string;
  onChange: (value: string) => void;
  size?: "large" | "xlarge";
}> = ({ placeholder, value, onChange, size = "large" }) => (
  <label className={`ui-search ui-search--${size}`}>
    <SearchIcon />
    <input
      type="search"
      value={value}
      placeholder={placeholder}
      aria-label={placeholder}
      spellCheck={false}
      onChange={(e) => onChange(e.target.value)}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !value) return;
        // Only the search: what it is in closes on the next Escape.
        e.stopPropagation();
        onChange("");
      }}
    />
    {value && (
      <button
        type="button"
        className="ui-search-clear"
        aria-label="Clear search"
        onClick={() => onChange("")}
      >
        <CloseIcon />
      </button>
    )}
  </label>
);

/** A box to tick, in a list or a form. A setting takes a `ToggleRow` instead.
 *  Put it in a `<label>`, so that its words tick it too. */
export const Checkbox: React.FC<Omit<React.ComponentProps<"input">, "type">> = ({
  className,
  ...rest
}) => (
  <input type="checkbox" className={`ui-check${className ? ` ${className}` : ""}`} {...rest} />
);

/** The same box where the card or row around it takes the click. */
export const CheckMark: React.FC<{ checked: boolean; className?: string }> = ({
  checked,
  className,
}) => (
  <span
    aria-hidden
    className={`ui-check${className ? ` ${className}` : ""}`}
    data-checked={checked}
  />
);

/** One choice out of two to four, all of them in view. It is as wide as its
 *  words, or as the box it is alone in. "small" is for a filter panel: each
 *  choice takes the room its words need, and they wrap when there is too
 *  little. An option that is only an icon needs a `name`. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
  size = "large",
}: {
  label: string;
  value: T;
  options: readonly { value: T; label: React.ReactNode; name?: string }[];
  onChange: (value: T) => void;
  size?: "small" | "regular" | "large";
}) {
  return (
    <div
      role="group"
      aria-label={label}
      className={`ui-joined ui-seg ui-seg--${size}`}
      style={
        {
          "--count": options.length,
          "--at": options.findIndex((o) => o.value === value),
        } as React.CSSProperties
      }
    >
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          className="ui-seg-option"
          aria-pressed={o.value === value}
          aria-label={o.name}
          data-tooltip={o.name}
          onClick={() => onChange(o.value)}
        >
          <span className="ui-seg-label">{o.label}</span>
        </button>
      ))}
    </div>
  );
}

/** One choice out of two to four, as icons in joined squares. The accent slides to
 *  the chosen one. `name` is its tooltip. */
export function IconSwitch<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly { value: T; name: string; icon: React.ReactNode }[];
  onChange: (value: T) => void;
}) {
  return (
    <div
      role="group"
      aria-label={label}
      className="ui-joined ui-icon-switch"
      style={
        {
          "--count": options.length,
          "--at": options.findIndex((o) => o.value === value),
        } as React.CSSProperties
      }
    >
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          className="ui-icon-switch-option"
          aria-pressed={o.value === value}
          aria-label={o.name}
          data-tooltip={o.name}
          data-tooltip-pos="below"
          onClick={() => onChange(o.value)}
        >
          {o.icon}
        </button>
      ))}
    </div>
  );
}

/** One choice out of a longer list. */
export function Select<T extends string | number>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly T[];
  onChange: (value: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useClickOutside(ref, open, () => setOpen(false));

  return (
    <div className={`ui-select${open ? " open" : ""}`} ref={ref}>
      <button
        className="ui-select-trigger"
        onClick={() => setOpen((v) => !v)}
        type="button"
        aria-label={`${label}: ${value}`}
        aria-expanded={open}
      >
        <span>{value}</span>
        <ChevronDownIcon className="ui-select-chevron" />
      </button>
      {open && (
        <div className="ui-select-list ui-float ui-float-tiles">
          <MenuTile>
            {options.map((o) => (
              <MenuItem
                key={o}
                chosen={o === value}
                onClick={() => {
                  onChange(o);
                  setOpen(false);
                }}
              >
                {o}
              </MenuItem>
            ))}
          </MenuTile>
        </div>
      )}
    </div>
  );
}
