import React, { useRef, useState } from "react";
import { useClickOutside } from "../hooks/useClickOutside";
import { CheckIcon, ChevronDownIcon } from "../components/icons";
import "./controls.css";

/** A one-line text box. `mono` is for text that is copied exactly, such as a
 *  key or an address. */
export const TextField: React.FC<React.ComponentProps<"input"> & { mono?: boolean }> = ({
  mono = false,
  className,
  ...rest
}) => (
  <input
    className={`ui-field${mono ? " ui-field--mono" : ""}${className ? ` ${className}` : ""}`}
    {...rest}
  />
);

/** A box to tick, in a list or a form. A setting takes a `ToggleRow` instead.
 *  Put it in a `<label>`, so that its words tick it too. */
export const Checkbox: React.FC<Omit<React.ComponentProps<"input">, "type">> = ({
  className,
  ...rest
}) => (
  <input type="checkbox" className={`ui-check${className ? ` ${className}` : ""}`} {...rest} />
);

/** One choice out of two or three, all of them in view. It is as wide as its
 *  words, or as the box it is alone in. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
  size = "large",
}: {
  label: string;
  value: T;
  options: readonly { value: T; label: React.ReactNode }[];
  onChange: (value: T) => void;
  size?: "regular" | "large";
}) {
  return (
    <div
      role="group"
      aria-label={label}
      className={`ui-seg ui-seg--${size}`}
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
          onClick={() => onChange(o.value)}
        >
          {o.label}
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
        <div className="ui-select-list">
          {options.map((o) => (
            <button
              key={o}
              type="button"
              className={`ui-select-option${o === value ? " active" : ""}`}
              onClick={() => {
                onChange(o);
                setOpen(false);
              }}
            >
              {o}
              {o === value && <CheckIcon size="small" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
