import React, { useEffect, useRef, useState } from "react";
import { Button } from "../../../design/Button";
import { SearchField } from "../../../design/Fields";
import { groupLook, LOOK_COLORS, LOOK_ICONS, LOOK_TOPICS } from "../../../looks";
import { ChipRow, FilterChip } from "../clipboard-screen/search-filter/FilterParts";
import { CheckIcon } from "../../icons";
import { DotMark } from "../../LabelIcon";
import "./GroupAvatar.css";

interface Props {
  /** The group id: picks the icon and colour when no choice is set. */
  id: string;
  icon?: string | null;
  color?: string | null;
  /** `md` on the Groups screen, `sm` in a menu. */
  size?: "sm" | "md";
}

export const GroupAvatar: React.FC<Props> = ({ id, icon, color, size = "md" }) => {
  const look = groupLook(id, icon, color);
  const Icon = look.icon.Icon;
  return (
    <span
      className={`group-avatar group-avatar--${size}`}
      style={{ "--group-hue": look.color.fill } as React.CSSProperties}
      aria-hidden
    >
      <Icon />
    </span>
  );
};

/** Icons by that name first, then the rest of a topic by that name. */
function findIcons(query: string) {
  const q = query.trim().toLowerCase();
  const named = (words: string) => words.toLowerCase().startsWith(q);
  const byName = LOOK_ICONS.filter((i) => named(i.label) || named(i.key));
  return [...byName, ...LOOK_ICONS.filter((i) => named(i.topic) && !byName.includes(i))];
}

export const ColorSwatches: React.FC<{
  color: string | null;
  onPick: (key: string) => void;
}> = ({ color, onPick }) => (
  <div className="group-look-colors" role="radiogroup" aria-label="Color">
    {LOOK_COLORS.map((c) => (
      <button
        key={c.key}
        type="button"
        role="radio"
        aria-checked={color === c.key}
        aria-label={c.label}
        data-tooltip={c.label}
        className={`group-look-swatch${color === c.key ? " is-on" : ""}`}
        style={{ background: c.fill }}
        onClick={() => onPick(c.key)}
      >
        {color === c.key && <CheckIcon size="1em" />}
      </button>
    ))}
  </div>
);

interface PickerProps {
  /** The key of the icon and colour shown now; `color` is null for a colour
   *  outside the set (a label's colour from before). */
  icon: string;
  color: string | null;
  /** The colour the chosen icon is drawn in. */
  hue: string;
  /** The text of the button that clears the choice; none when nothing is chosen. */
  reset?: string;
  /** Offer a plain dot (key `dot`) before the icons: labels only. */
  dot?: boolean;
  /** One field at a time; the other is left as it is. Empty keys clear the choice. */
  onPick: (change: { icon?: string; color?: string }) => void;
}

/** The choices that are not a topic: every icon, topic by topic, and the ones people
 *  reach for first. */
const ALL = "All";
const POPULAR = "Popular";
const POPULAR_ICONS = 28;

/** One topic of icons at a time, or all of them; the search looks in all. */
export const IconChoice: React.FC<
  Pick<PickerProps, "icon" | "hue" | "dot"> & { onPick: (icon: string) => void }
> = ({ icon, hue, dot, onPick }) => {
  const [topic, setTopic] = useState<string>(ALL);
  const [query, setQuery] = useState("");
  const q = query.trim();
  // Where this scrolls by itself (NewGroup.css), other icons start at the top.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (box.current) box.current.scrollTop = 0;
  }, [topic, q]);
  const shown = q
    ? findIcons(q)
    : topic === POPULAR
      ? LOOK_ICONS.slice(0, POPULAR_ICONS)
      : topic === ALL
        ? LOOK_TOPICS.flatMap((t) => LOOK_ICONS.filter((i) => i.topic === t))
        : LOOK_ICONS.filter((i) => i.topic === topic);
  /** Whether a topic's name goes above this icon. */
  const startsTopic = (at: number) =>
    !q && topic === ALL && shown[at].topic !== shown[at - 1]?.topic;

  const option = (key: string, label: string, drawing: React.ReactNode) => (
    <button
      key={key}
      type="button"
      role="radio"
      aria-checked={icon === key}
      aria-label={label}
      data-tooltip={label}
      className={`group-look-icon${icon === key ? " is-on" : ""}`}
      style={icon === key ? ({ "--group-hue": hue } as React.CSSProperties) : undefined}
      onClick={() => onPick(key)}
    >
      {drawing}
    </button>
  );

  return (
    <>
      <SearchField placeholder="Search icons" value={query} onChange={setQuery} />
      <div ref={box} className="group-look-found">
        {!q && (
          <ChipRow>
            {[ALL, POPULAR, ...LOOK_TOPICS].map((t) => (
              <FilterChip key={t} label={t} on={topic === t} onToggle={() => setTopic(t)} />
            ))}
          </ChipRow>
        )}
        <div className="group-look-icons" role="radiogroup" aria-label="Icon">
          {dot &&
            !q &&
            (topic === POPULAR || topic === ALL) &&
            option("dot", "Dot", <DotMark size="large" />)}
          {shown.map(({ key, label, topic: of, Icon }, at) => (
            <React.Fragment key={key}>
              {startsTopic(at) && <div className="group-look-topic">{of}</div>}
              {option(key, label, <Icon />)}
            </React.Fragment>
          ))}
          {shown.length === 0 && <p className="group-look-none">No icon by that name.</p>}
        </div>
      </div>
    </>
  );
};

/** The icon and colour choice of a group or a label. */
export const LookPicker: React.FC<PickerProps> = ({ icon, color, hue, reset, dot, onPick }) => (
  <div className="group-look">
    <div className="group-look-label">Color</div>
    <ColorSwatches color={color} onPick={(key) => onPick({ color: key })} />
    <div className="group-look-label">Icon</div>
    <IconChoice icon={icon} hue={hue} dot={dot} onPick={(key) => onPick({ icon: key })} />
    {reset && (
      <Button
        size="regular"
        className="group-look-reset"
        onClick={() => onPick({ icon: "", color: "" })}
      >
        {reset}
      </Button>
    )}
  </div>
);

/** A group's picker: "Use the automatic look" returns it to the pick from the id. */
export const GroupLookPicker: React.FC<{
  id: string;
  icon?: string | null;
  color?: string | null;
  onPick: PickerProps["onPick"];
}> = ({ id, icon, color, onPick }) => {
  const look = groupLook(id, icon, color);
  return (
    <LookPicker
      icon={look.icon.key}
      color={look.color.key}
      hue={look.color.fill}
      reset={icon || color ? "Use the automatic look" : undefined}
      onPick={onPick}
    />
  );
};

export default GroupAvatar;
