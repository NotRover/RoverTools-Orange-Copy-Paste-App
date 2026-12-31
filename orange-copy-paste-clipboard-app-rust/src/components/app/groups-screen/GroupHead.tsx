import React, { useLayoutEffect, useRef, useState } from "react";
import type { Group } from "../../../types";
import { IconButton } from "../../../design/Button";
import {
  inKindOrder,
  TYPE_LABELS,
  TypeIcon,
  type ItemType,
} from "../../entry-types/EntryTypePill";
import { CloseIcon, PaletteIcon } from "../../icons";
import GroupAvatar from "./GroupAvatar";
import "./GroupHead.css";

/** One kind of item and how many there are. */
export type TypeCount = { key: ItemType; count: number };

const kindName = (kind: ItemType) =>
  kind === "notes" ? "Notes" : TYPE_LABELS[kind as keyof typeof TYPE_LABELS];

/** The counts, on one line. The smallest ones that have no room are left to a "+N". */
const Kinds: React.FC<{
  kinds: TypeCount[];
  marked: ItemType | null;
  onMark: (kind: ItemType | null) => void;
}> = ({ kinds, marked, onMark }) => {
  const row = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(kinds.length);
  const most = [...kinds].sort((a, b) => b.count - a.count);
  const kept = most.slice(0, room);
  const rest = kinds.filter((k) => !kept.includes(k));

  // Again when a number changes, which changes its width.
  const numbers = most.map((k) => `${k.key} ${k.count}`).join();
  useLayoutEffect(() => {
    const el = row.current;
    if (!el) return;
    const fit = () => {
      if (el.clientWidth === 0) return;
      const gap = parseFloat(getComputedStyle(el).columnGap);
      const width = (key: string) =>
        el.querySelector(`[data-kind="${key}"]`)!.getBoundingClientRect().width + gap;
      const widths = numbers.split(",").map((n) => width(n.split(" ")[0]));
      // The last one needs no gap after it.
      const free = el.clientWidth + gap;
      const sum = (n: number) => widths.slice(0, n).reduce((a, b) => a + b, 0);
      let n = widths.length;
      if (sum(n) > free) do n--; while (n > 0 && sum(n) + width("rest") > free);
      setRoom(n);
    };
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(el);
    return () => sizes.disconnect();
  }, [numbers]);

  const restNames = rest.map((k) => `${kindName(k.key)}: ${k.count.toLocaleString()}`).join(", ");
  // What has no room stays, unseen, to be measured.
  const look = (shown: boolean, lit: boolean) =>
    `gp-kind${shown ? "" : " gp-kind--out"}${marked && !lit ? " faded" : ""}`;
  return (
    <div className="gp-kinds" ref={row}>
      {kinds.map((k) => (
        <span
          key={k.key}
          data-kind={k.key}
          className={look(kept.includes(k), marked === k.key)}
          role="img"
          aria-label={`${kindName(k.key)}: ${k.count}`}
          data-tooltip={kindName(k.key)}
          data-tooltip-pos="below"
          onMouseEnter={() => onMark(k.key)}
        >
          <span className={`gp-kind-icon type-tint--${k.key}`}>
            <TypeIcon type={k.key} size="large" />
          </span>
          {k.count.toLocaleString()}
        </span>
      ))}
      <span
        data-kind="rest"
        className={look(rest.length > 0, rest.some((k) => k.key === marked))}
        role="img"
        aria-label={restNames}
        data-tooltip={restNames}
        data-tooltip-pos="below"
        onMouseEnter={() => onMark(null)}
      >
        +{rest.length}
      </span>
    </div>
  );
};

/** The top of the right column: the group, and what is in it by kind. */
export const GroupHead: React.FC<{
  group: Group;
  /** As chosen in the picker, before it is saved. */
  icon?: string | null;
  color?: string | null;
  text: string;
  kinds: TypeCount[];
  /** Opens the picker. Only for someone who may change the icon. */
  onLook?: () => void;
  onClose?: () => void;
}> = ({ group, icon, color, text, kinds, onLook, onClose }) => {
  const [over, setOver] = useState<ItemType | null>(null);
  // The last item of a kind may be gone while it is pointed at.
  const marked = kinds.some((k) => k.key === over) ? over : null;
  const all = [...kinds].sort(inKindOrder);
  return (
    <header className="gp-head">
      <div className="gp-head-top">
        <GroupAvatar id={group.id} icon={icon} color={color} />
        <div className="gp-head-text">
          <div className="gp-head-line">
            <span className="gp-name">{group.name}</span>
            {onLook && (
              <IconButton size="regular" label="Change icon and color" onClick={onLook}>
                <PaletteIcon size="large" />
              </IconButton>
            )}
            {onClose && (
              <IconButton size="regular" label="Close" onClick={onClose}>
                <CloseIcon size="large" />
              </IconButton>
            )}
          </div>
          <span className="gp-sub">{text}</span>
        </div>
      </div>
      {kinds.length > 0 && (
        <div onMouseLeave={() => setOver(null)}>
          <div className="gp-bar" aria-hidden="true">
            {all.map((k) => (
              <span
                key={k.key}
                className={`type-tint--${k.key}${marked && marked !== k.key ? " faded" : ""}`}
                style={{ flexGrow: k.count }}
                onMouseEnter={() => setOver(k.key)}
              />
            ))}
          </div>
          <Kinds key={group.id} kinds={all} marked={marked} onMark={setOver} />
        </div>
      )}
    </header>
  );
};
