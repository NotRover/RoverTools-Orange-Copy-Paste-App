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

/** In parts of a hundred: the space between two kinds, the least a kind gets,
 *  and the least that has room for an icon on the ring. */
const GAP = 1.2;
const LEAST = 0.6;
const ICON_FITS = 10;

/** The wall of the ring, in units of its 200-unit box. */
const WALL = { inner: 62, outer: 82 };
/** How far the wall grows, both ways, for the kind under the pointer. */
const GROW = 3;

/** One kind's piece of the ring, with round ends. `from` and `length` are in
 *  parts of a hundred, clockwise from the top. */
function piece(from: number, length: number, grow: number) {
  const inner = WALL.inner - grow;
  const outer = WALL.outer + grow;
  const at = (radius: number, angle: number) =>
    `${(100 + radius * Math.sin(angle)).toFixed(2)} ${(100 - radius * Math.cos(angle)).toFixed(2)}`;
  const arc = (radius: number, sweep: 0 | 1, to: string) =>
    `A${radius} ${radius} 0 0 ${sweep} ${to}`;
  // The only kind there is: a closed ring.
  if (length === 100) {
    const ring = (radius: number, sweep: 0 | 1) =>
      `M${at(radius, 0)}${arc(radius, sweep, at(radius, Math.PI))}${arc(radius, sweep, at(radius, 0))}Z`;
    return ring(outer, 1) + ring(inner, 0);
  }
  const start = (from / 100) * 2 * Math.PI;
  const end = ((from + length) / 100) * 2 * Math.PI;
  const middle = (start + end) / 2;
  // Half the wall, or as much as a narrow piece has room for.
  const narrow = Math.sin(Math.min(middle - start, Math.PI / 2));
  const round = Math.min(
    (outer - inner) / 2,
    narrow < 1 ? (inner * narrow) / (1 - narrow) : Infinity,
  );
  const turnOut = Math.asin(round / (outer - round));
  const turnIn = Math.asin(round / (inner + round));
  const sideOut = (outer - round) * Math.cos(turnOut);
  const sideIn = (inner + round) * Math.cos(turnIn);
  // Each long side is two arcs, so neither is ever more than half a turn.
  return [
    `M${at(sideOut, start)}`,
    arc(round, 1, at(outer, start + turnOut)),
    arc(outer, 1, at(outer, middle)),
    arc(outer, 1, at(outer, end - turnOut)),
    arc(round, 1, at(sideOut, end)),
    `L${at(sideIn, end)}`,
    arc(round, 1, at(inner, end - turnIn)),
    arc(inner, 0, at(inner, middle)),
    arc(inner, 0, at(inner, start + turnIn)),
    arc(round, 1, at(sideIn, start)),
    "Z",
  ].join("");
}

const percent = (share: number) => (share < 1 ? "<1%" : `${Math.round(share)}%`);

/** The share of each kind as a ring, with its icon on it and the counts beside
 *  it. Pointing at a kind, on the ring or in the list, makes its piece thicker
 *  and puts its share in the middle. A piece too short for an icon shows it only
 *  then. */
const Donut: React.FC<{ rows: HeldRow[]; total: number; opening: boolean }> = ({
  rows,
  total,
  opening,
}) => {
  const [over, setOver] = useState<string | null>(null);
  let before = 0;
  const kinds = rows.map((row) => {
    const share = (row.count / total) * 100;
    const length = rows.length > 1 ? Math.max(LEAST, share - GAP) : 100;
    const middle = before + share / 2;
    before += share;
    const turn = (middle / 100) * 2 * Math.PI;
    return {
      ...row,
      share,
      from: middle - length / 2,
      length,
      icon: <TypeIcon type={row.key} size="regular" />,
      // The middle of its piece, from the top left corner.
      spot: { left: `${50 + 36 * Math.sin(turn)}%`, top: `${50 - 36 * Math.cos(turn)}%` },
    };
  });
  const shown = kinds.find((k) => k.key === over);
  return (
    <div className="acct-donut">
      <div className="acct-ring" aria-hidden="true" onMouseLeave={() => setOver(null)}>
        <svg viewBox="0 0 200 200">
          {kinds.map((k) => (
            <path
              key={k.key}
              className={`acct-slice type-tint--${k.tint}`}
              d={piece(k.from, k.length, k === shown ? GROW : 0)}
              onMouseEnter={() => setOver(k.key)}
              onClick={opening ? undefined : k.open}
            />
          ))}
        </svg>
        {kinds.map((k) => (
          <span
            key={k.key}
            className={`acct-ring-icon type-tint--${k.tint}${k === shown ? " over" : ""}${
              k.share < ICON_FITS ? " small" : ""
            }`}
            style={k.spot}
            onMouseEnter={() => setOver(k.key)}
            onClick={opening ? undefined : k.open}
          >
            {k.icon}
          </span>
        ))}
        <span className="acct-ring-middle">
          <b>{shown ? percent(shown.share) : total.toLocaleString()}</b>
          {shown?.label ?? (total === 1 ? "item" : "items")}
        </span>
      </div>
      <div className="acct-kinds">
        {kinds.map((k) => (
          <button
            key={k.key}
            type="button"
            className="acct-kind"
            onClick={k.open}
            onMouseEnter={() => setOver(k.key)}
            onMouseLeave={() => setOver(null)}
            onFocus={() => setOver(k.key)}
            onBlur={() => setOver(null)}
            disabled={opening}
          >
            <span className={`acct-kind-icon type-tint--${k.tint}`}>
              {k.icon}
            </span>
            <span className="acct-kind-name">{k.label}</span>
            {k.count.toLocaleString()}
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
    {held && <Donut key={view} rows={held.rows} total={held.total} opening={opening} />}
    {note && <p className="acct-held-note">{note}</p>}
    {!held && action}
  </section>
);
