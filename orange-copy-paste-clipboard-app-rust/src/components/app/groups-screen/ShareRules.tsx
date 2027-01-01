import React, { useEffect, useMemo, useRef, useState } from "react";
import type { DisplayKind, SendFilter } from "../../../types";
import { labelColor } from "../../../types";
import { InfoButton } from "../../../design/Info";
import { ChevronDownIcon } from "../../icons";
import { LabelIcon } from "../../LabelIcon";
import { TYPE_LABELS, TypeIcon } from "../../entry-types/EntryTypePill";
import {
  ALL_DISPLAY_KINDS,
  ChipRow,
  FilterChip,
  LabelChips,
} from "../clipboard-screen/search-filter/FilterParts";
import { ContentSegment } from "./ContentSegment";
import "./ShareRules.css";

const CONTENT_WORDS: Record<SendFilter["content"], string> = {
  both: "All items",
  clipboard: "Clipboard only",
  notes: "Notes only",
};

/** A type's own color, set by the `type-tint--` class around its chip. */
const TYPE_CHIP = {
  bg: "color-mix(in srgb, var(--type-color) 18%, transparent)",
  fg: "var(--type-color)",
};

/** One line: a name and what is chosen. Pressed, it unfolds the chips to choose from,
 *  which then show the choice themselves. */
const PickLine: React.FC<{
  name: string;
  /** The choice in words, for a screen reader. */
  chosen: string;
  /** The choice as it is drawn. */
  value: React.ReactNode;
  info?: React.ReactNode;
  open: boolean;
  onToggle: () => void;
  children: React.ReactNode;
}> = ({ name, chosen, value, info, open, onToggle, children }) => {
  const fold = useRef<HTMLDivElement>(null);
  // Opened at the bottom of the column, the chips would be out of view.
  useEffect(() => {
    const el = fold.current;
    if (!open || !el) return;
    // None when the system asks for less motion.
    const unfolding = el.getAnimations();
    void Promise.allSettled(unfolding.map((a) => a.finished)).then(() =>
      el.scrollIntoView({ block: "nearest", behavior: unfolding.length ? "smooth" : "auto" }),
    );
  }, [open]);
  return (
    <>
      <div className="gp-line">
        {/* The whole line is the button. It lies over the words, and the "?" over it. */}
        <button
          type="button"
          className="gp-line-open"
          aria-label={`${name}: ${chosen}`}
          aria-expanded={open}
          onClick={onToggle}
        />
        <span className="gp-line-name">
          {name}
          {info}
        </span>
        <span className="gp-line-value">
          <span className="gp-line-chosen">{value}</span>
          <ChevronDownIcon size="medium" className="gp-line-arrow" />
        </span>
      </div>
      <div
        ref={fold}
        className={`ui-fold${open ? " open" : ""}`}
        inert={!open}
      >
        <div>
          <div className="gp-chips" role="group" aria-label={name}>
            {children}
          </div>
        </div>
      </div>
    </>
  );
};

/** Which new items are shared out. It folds out under its switch. */
export const ShareRules: React.FC<{
  filter: SendFilter;
  onFilter: (next: SendFilter) => void;
  availableLabels: string[];
}> = ({ filter, onFilter, availableLabels }) => {
  /** The line that is unfolded. One at a time, to keep the column short. */
  const [open, setOpen] = useState<"types" | "labels" | null>(null);
  const toggle = (line: "types" | "labels") => setOpen(open === line ? null : line);

  /* The stored empty list means every type - that is what the sync engine reads - so it
     draws as every type ticked, and what you see is what leaves this machine. Ticking the
     last one back collapses to the empty list again. The final tick cannot come off: a
     rule that shares nothing is a rule that should be switched off instead. */
  const kinds = useMemo(
    () => new Set(filter.kinds.length > 0 ? (filter.kinds as DisplayKind[]) : ALL_DISPLAY_KINDS),
    [filter.kinds],
  );
  const allKinds = kinds.size === ALL_DISPLAY_KINDS.length;

  const toggleKind = (k: DisplayKind) => {
    const next = new Set(kinds);
    if (!next.delete(k)) next.add(k);
    if (next.size === 0) return;
    onFilter({
      ...filter,
      kinds:
        next.size === ALL_DISPLAY_KINDS.length ? [] : ALL_DISPLAY_KINDS.filter((x) => next.has(x)),
    });
  };

  const toggleLabel = (name: string) =>
    onFilter({
      ...filter,
      labels: filter.labels.includes(name)
        ? filter.labels.filter((x) => x !== name)
        : [...filter.labels, name],
    });

  // A label in the rule that is on no item any more can still be taken out of it.
  const labels = [...availableLabels, ...filter.labels.filter((x) => !availableLabels.includes(x))];
  const [first, ...more] = filter.labels;

  return (
    <div className="gp-rules">
      <div className="gp-line">
        {CONTENT_WORDS[filter.content]}
        <ContentSegment
          label="What to share"
          value={filter.content === "both" ? "all" : filter.content}
          onChange={(kind) =>
            onFilter({
              ...filter,
              content: kind === "all" ? "both" : kind,
              // Notes have no clipboard type, so the type rule stops applying. Drop it
              // rather than hiding a selection that quietly comes back on the way out.
              kinds: kind === "notes" ? [] : filter.kinds,
            })
          }
        />
      </div>

      <div
        className={`ui-fold${filter.content === "notes" ? "" : " open"}`}
        inert={filter.content === "notes"}
      >
        <div>
          <PickLine
            name="Types"
            open={open === "types"}
            onToggle={() => toggle("types")}
            chosen={allKinds ? "all" : [...kinds].map((k) => TYPE_LABELS[k]).join(", ")}
            value={ALL_DISPLAY_KINDS.map((k) => (
              <span key={k} className={`gp-type type-tint--${k}${kinds.has(k) ? " is-on" : ""}`}>
                <TypeIcon type={k} size="medium" />
              </span>
            ))}
          >
            <ChipRow>
              <FilterChip
                label="All"
                on={allKinds}
                onToggle={() => onFilter({ ...filter, kinds: [] })}
              />
              {ALL_DISPLAY_KINDS.map((k) => (
                <span key={k} className={`gp-chip type-tint--${k}`}>
                  <FilterChip
                    label={TYPE_LABELS[k]}
                    icon={<TypeIcon type={k} size="medium" />}
                    color={TYPE_CHIP}
                    on={kinds.has(k)}
                    title={
                      kinds.size === 1 && kinds.has(k)
                        ? "Keep one type, or turn sharing off"
                        : undefined
                    }
                    onToggle={() => toggleKind(k)}
                  />
                </span>
              ))}
            </ChipRow>
          </PickLine>
        </div>
      </div>

      <PickLine
        name="Labels"
        open={open === "labels"}
        onToggle={() => toggle("labels")}
        chosen={filter.labels.join(", ") || "any"}
        info={
          <InfoButton title="Labels">
            An item is checked once, when it is created. A label you pick in the copy popup
            counts, one you add later does not. Any label also covers items without one.
          </InfoButton>
        }
        value={
          first === undefined ? (
            "Any"
          ) : (
            <>
              <span className="gp-line-label" style={{ background: labelColor(first).bg }}>
                <LabelIcon name={first} size="medium" />
                <span>{first}</span>
              </span>
              {more.length > 0 && `+${more.length}`}
            </>
          )
        }
      >
        <LabelChips
          labels={labels}
          selected={new Set(filter.labels)}
          onToggle={toggleLabel}
          leading={
            <FilterChip
              label="Any"
              on={filter.labels.length === 0}
              onToggle={() => onFilter({ ...filter, labels: [] })}
            />
          }
        />
        {labels.length === 0 && (
          <p className="gp-chips-note">You have no labels yet, so every item counts.</p>
        )}
      </PickLine>
    </div>
  );
};
