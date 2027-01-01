import React, { useState } from "react";
import { OpenRow } from "../../../design/Rows";
import { CloudIcon, DesktopIcon } from "../../icons";
import { TypeIcon, type ItemType } from "../../entry-types/EntryTypePill";

export type HeldView = "device" | "cloud";

/** What one place holds. */
type Held = {
  /** Null when there is nothing to show, and `note` says why. */
  items: { rows: HeldRow[]; total: number } | null;
  note: string | null;
  /** Shown while there is no count. */
  action?: React.ReactNode;
};

/** One kind of item, how many there are, and the list a click opens. */
export type HeldRow = {
  key: ItemType;
  /** Names the kind's color, the same one its chip on a card has. */
  tint: string;
  label: string;
  count: number;
  open: () => void;
};

/** The ring, in units of its 120-unit box. */
const OUTER = 60;
const INNER = 46;
const GAP = 2;
const CORNER = 3;
/** The least of the ring a kind gets, so that one item among thousands shows. */
const LEAST = 0.03;

/** One kind's piece of the ring, between two parts of a full turn. It is drawn
 *  smaller by CORNER, and a line of that width around it rounds the corners. */
function piece(from: number, to: number) {
  const middle = (from + to) * Math.PI;
  const half = (to - from) * Math.PI;
  const edge = (radius: number) => Math.max(0.001, half - (CORNER + GAP / 2) / radius);
  const at = (radius: number, angle: number) =>
    `${60 + radius * Math.sin(angle)} ${60 - radius * Math.cos(angle)}`;
  const outer = OUTER - CORNER;
  const inner = INNER + CORNER;
  const long = half > Math.PI / 2 ? 1 : 0;
  return (
    `M${at(outer, middle - edge(outer))}` +
    `A${outer} ${outer} 0 ${long} 1 ${at(outer, middle + edge(outer))}` +
    `L${at(inner, middle + edge(inner))}` +
    `A${inner} ${inner} 0 ${long} 0 ${at(inner, middle - edge(inner))}Z`
  );
}

/** A ring with the total in it, and a row per kind beside it. Pointing at a kind
 *  in either one marks it in both: its row fills, and the rest of the ring fades. */
const Kinds: React.FC<{ rows: HeldRow[]; total: number; opening: boolean }> = ({
  rows,
  total,
  opening,
}) => {
  const [over, setOver] = useState<ItemType | null>(null);
  // The kind may be gone since: its last item was deleted.
  const marked = rows.some((r) => r.key === over) ? over : null;
  const sizes = rows.map((r) => Math.max(LEAST, r.count / total));
  const whole = sizes.reduce((sum, size) => sum + size, 0);
  let end = 0;
  return (
    <div className="acct-kinds">
      <div className="acct-ring" aria-hidden="true">
        <svg viewBox="0 0 120 120" onMouseLeave={() => setOver(null)}>
          {rows.map((r, i) => {
            const start = end;
            end += sizes[i] / whole;
            const shared = {
              className: `type-tint--${r.tint}${marked && marked !== r.key ? " faded" : ""}`,
              onMouseEnter: () => setOver(r.key),
              onClick: opening ? undefined : r.open,
            };
            return rows.length === 1 ? (
              <circle
                key={r.key}
                {...shared}
                cx={60}
                cy={60}
                r={(OUTER + INNER) / 2}
                fill="none"
                strokeWidth={OUTER - INNER}
              />
            ) : (
              <path key={r.key} {...shared} d={piece(start, end)} strokeWidth={2 * CORNER} />
            );
          })}
        </svg>
        <span className="acct-ring-total">
          <b>{total.toLocaleString()}</b>
          {total === 1 ? "item" : "items"}
        </span>
      </div>
      <div className="acct-kind-list" onMouseLeave={() => setOver(null)}>
        {rows.map((r) => (
          <button
            key={r.key}
            type="button"
            className={`acct-kind${marked === r.key ? " over" : ""}`}
            onClick={r.open}
            onMouseEnter={() => setOver(r.key)}
            onFocus={() => setOver(r.key)}
            onBlur={() => setOver(null)}
            disabled={opening}
          >
            <span className={`acct-kind-icon type-tint--${r.tint}`}>
              <TypeIcon type={r.key} size="regular" />
            </span>
            <span className="acct-kind-name">{r.label}</span>
            {r.count.toLocaleString()}
          </button>
        ))}
      </div>
    </div>
  );
};

const PLACES = [
  { key: "device", label: "This device", Icon: DesktopIcon },
  { key: "cloud", label: "Cloud", Icon: CloudIcon },
] as const;

/** What this device and the cloud hold, under the profile: a row with the total for
 *  each, which opens to its kinds. One is open at a time. */
export const HeldItems: React.FC<{
  /** The open row, or null when both are closed. */
  view: HeldView | null;
  onView: React.Dispatch<React.SetStateAction<HeldView | null>>;
  held: Record<HeldView, Held>;
  /** A kind is on its way to opening. */
  opening: boolean;
}> = ({ view, onView, held, opening }) => (
  <section className="ui-group ui-group--small acct-held" aria-label="What you have">
    {PLACES.map(({ key, label, Icon }) => {
      const { items, note, action } = held[key];
      return (
        <OpenRow
          key={key}
          name="acct-held"
          lead={
            <span className="acct-held-icon">
              <Icon size="xlarge" />
            </span>
          }
          label={label}
          value={items?.total.toLocaleString()}
          open={view === key}
          // Opening one closes the other, which reports that too.
          onToggle={(open) => onView((was) => (open ? key : was === key ? null : was))}
        >
          <div className="acct-held-body">
            {items && <Kinds rows={items.rows} total={items.total} opening={opening} />}
            {note && <p className="acct-held-note">{note}</p>}
            {!items && action}
          </div>
        </OpenRow>
      );
    })}
  </section>
);
