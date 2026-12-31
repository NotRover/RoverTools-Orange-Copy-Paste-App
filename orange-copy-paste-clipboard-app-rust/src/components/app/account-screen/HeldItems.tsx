import React, { useState } from "react";
import { Segmented } from "../../../design/Fields";
import { TypeIcon, type ItemType } from "../../entry-types/EntryTypePill";

type HeldView = "device" | "cloud";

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
  // The kind may be gone after a switch between this device and the cloud.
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

/** What this device or the cloud holds, by kind, under the profile. One ring
 *  with a switch rather than two: where everything is synced they say the same. */
export const HeldItems: React.FC<{
  view: HeldView;
  onView: (view: HeldView) => void;
  /** Null when there is nothing to show, and `note` says why. */
  held: { rows: HeldRow[]; total: number } | null;
  note: string | null;
  /** Shown while there is no count. */
  action?: React.ReactNode;
  /** A row is on its way to opening. */
  opening: boolean;
}> = ({ view, onView, held, note, action, opening }) => (
  <section className="acct-side-tile acct-held" aria-label="What you have">
    <Segmented
      size="regular"
      label="Which items to count"
      value={view}
      options={[
        { value: "device", label: "This device" },
        { value: "cloud", label: "Cloud" },
      ]}
      onChange={onView}
    />
    {held && <Kinds rows={held.rows} total={held.total} opening={opening} />}
    {note && <p className="acct-held-note">{note}</p>}
    {!held && action}
  </section>
);
