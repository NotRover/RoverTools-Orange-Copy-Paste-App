import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import { CloseIcon, EditIcon, PinIcon, PlusIcon, TrashIcon } from "../components/icons";
import { ICON_SIZES, type IconSize } from "../materialIcon";
import { Button, IconButton, JoinedButtons } from "./Button";
import { CheckMark, Checkbox, SearchField, IconSwitch, Segmented, Select, TextField } from "./Fields";
import { InfoButton, InfoCard, TilePicture } from "./Info";
import { MenuItem, MenuTile } from "./Menu";
import { Block, IconTile, OpenRow, RowInfo, SubToggle, ToggleRow } from "./Rows";
import { FoldHeading, Timeline, TimelineDay } from "./Timeline";
import tokensCss from "./tokens.css?raw";
import "./tokens.css";
import "./gallery.css";

/* Every named colour and size and every shared control, in both themes. Open it
 * from the dev server at /src/design/gallery.html; it is not part of the app.
 * The names are read out of tokens.css, so a new one shows up by itself. */

const NAMES = [
  ...new Set(
    [...tokensCss.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/^\s*(--[\w-]+):/gm)].map((m) => m[1]),
  ),
];
const starting = (...prefixes: string[]) =>
  NAMES.filter((n) => prefixes.some((p) => n.startsWith(p)));

const FONTS = starting("--font-");
const WEIGHTS = starting("--weight-");
const FAMILIES = starting("--family-");
const CORNERS = starting("--radius-");
const HEIGHTS = starting("--control-", "--chip-h");
const GAPS = starting("--gap-");
const SPEEDS = starting("--speed-");
const EASES = starting("--ease-");
const SHADOWS = starting("--shadow", "--focus-ring");
const sizes = new Set([
  ...FONTS, ...WEIGHTS, ...FAMILIES, ...CORNERS, ...HEIGHTS, ...GAPS, ...SPEEDS, ...EASES, ...SHADOWS,
]);
const COLOURS = NAMES.filter((n) => !sizes.has(n));

/** What a size is set to. Sizes are the same in both themes. */
const value = (name: string) =>
  getComputedStyle(document.documentElement).getPropertyValue(name).trim();

const Part: React.FC<{ title: string; children: React.ReactNode }> = ({ title, children }) => (
  <section className="gal-part">
    <h2>{title}</h2>
    {children}
  </section>
);

const Name: React.FC<{ name: string; plain?: boolean }> = ({ name, plain = false }) => (
  <code className="gal-name">
    {name}
    {!plain && <span>{value(name)}</span>}
  </code>
);

const GROUPS: React.ComponentProps<typeof TilePicture>["groups"] = [
  { label: "The group it is about", on: true, tiles: [{ type: "file" }, { type: "image", note: "Large" }] },
  { label: "The other", tiles: [{ type: "text", small: true }, { type: "notes", small: true }] },
];

const Controls: React.FC = () => {
  const [on, setOn] = useState(true);
  const [sub, setSub] = useState(false);
  const [query, setQuery] = useState("");
  const [ticked, setTicked] = useState(true);
  const [count, setCount] = useState(3);
  const [open, setOpen] = useState(true);
  const [mode, setMode] = useState<"auto" | "manual">("auto");
  return (
    <>
      <Part title="Buttons">
        {(["large", "regular", "small"] as const).map((size) => (
          <div className="gal-line" key={size}>
            <Button size={size} kind="primary">
              <PlusIcon /> Create
            </Button>
            <Button size={size}>
              <EditIcon /> Edit
            </Button>
            <Button size={size} kind="quiet">
              Cancel
            </Button>
            <Button size={size} kind="danger">
              <TrashIcon /> Delete
            </Button>
            <Button size={size} kind="done">
              Copied
            </Button>
            <Button size={size} aria-pressed>
              On
            </Button>
            <Button size={size} disabled>
              Disabled
            </Button>
            <IconButton size={size} label="Close">
              <CloseIcon />
            </IconButton>
          </div>
        ))}
        <div className="gal-line">
          <JoinedButtons label="Joined">
            <Button size="regular">
              <EditIcon /> Edit
            </Button>
            <Button size="regular">Copy</Button>
            <IconButton size="regular" kind="fill" label="More">
              <PlusIcon />
            </IconButton>
          </JoinedButtons>
          <IconSwitch
            label="Mode"
            value={mode}
            options={[
              { value: "auto", name: "Auto", icon: <PlusIcon size="large" /> },
              { value: "manual", name: "Manual", icon: <EditIcon size="large" /> },
            ]}
            onChange={setMode}
          />
        </div>
      </Part>
      <Part title="Menus">
        <div className="gal-line">
          <div className="ui-float ui-float-tiles">
            <MenuTile>
              <MenuItem icon={<EditIcon />}>Edit</MenuItem>
              <MenuItem icon={<PlusIcon />} end="2">Add</MenuItem>
              <MenuItem icon={<PlusIcon />} aria-disabled>Off</MenuItem>
            </MenuTile>
            <MenuTile>
              <MenuItem danger icon={<TrashIcon />}>Delete</MenuItem>
            </MenuTile>
          </div>
          <div className="ui-float ui-float-tiles">
            <MenuTile>
              <MenuItem chosen>Chosen</MenuItem>
              <MenuItem on hue="var(--blue)">On, in its color</MenuItem>
              <MenuItem>Not on</MenuItem>
            </MenuTile>
          </div>
          <div className="ui-float ui-float-tile">
            <MenuItem>One surface</MenuItem>
            <p className="ui-menu-note">For everything that is not split</p>
          </div>
        </div>
      </Part>
      <Part title="Fields">
        <div className="gal-line">
          <TextField placeholder="Name" aria-label="Name" />
          <TextField mono defaultValue="sk-live" aria-label="Prefix" />
          <TextField disabled defaultValue="Disabled" aria-label="Disabled field" />
          <Select label="Count" value={count} options={[1, 2, 3]} onChange={setCount} />
        </div>
        <div className="gal-line">
          <TextField size="regular" placeholder="Regular" aria-label="Regular field" />
          <TextField size="small" placeholder="Small" aria-label="Small field" />
          <TextField size="regular" aria-invalid defaultValue="Taken" aria-label="Refused field" />
          <SearchField placeholder="Search" value={query} onChange={setQuery} />
        </div>
        <div className="gal-line">
          {(["large", "regular", "small"] as const).map((size) => (
            <Segmented
              key={size}
              size={size}
              label="Mode"
              value={mode}
              options={[
                { value: "auto", label: "Auto" },
                { value: "manual", label: "Manual" },
              ]}
              onChange={setMode}
            />
          ))}
        </div>
        <label className="gal-line">
          <Checkbox checked={ticked} onChange={() => setTicked((t) => !t)} />
          Checkbox
        </label>
        <div className="gal-line">
          <CheckMark checked />
          <CheckMark checked={false} />
          Check mark
        </div>
      </Part>
      <Part title="Info">
        <div className="gal-line">
          Storage
          <InfoButton title="Storage" picture={<TilePicture groups={GROUPS} />}>
            Files and larger images take storage.
          </InfoButton>
        </div>
        <InfoCard title="Storage" picture={<TilePicture groups={GROUPS} />}>
          Files and larger images take storage.
        </InfoCard>
      </Part>
      <Part title="Rows">
        <Block title="Block title">
          <ToggleRow
            label="Toggle row"
            desc="The whole row is the switch."
            active={on}
            defaultActive
            onToggle={() => setOn((o) => !o)}
          >
            <SubToggle
              label="Sub toggle"
              active={sub}
              defaultActive={false}
              onToggle={() => setSub((s) => !s)}
            />
          </ToggleRow>
          <div className="ui-row">
            <RowInfo label="Row with a control" desc="Not at its default, and synced." changed synced />
            <Button>Open</Button>
          </div>
          <OpenRow
            name="gallery"
            lead={
              <IconTile>
                <PlusIcon size="xlarge" />
              </IconTile>
            }
            label="Row that opens"
            desc="With an icon tile."
            value="24"
          >
            <p className="ui-row-desc" style={{ margin: 0, padding: "0 18px 14px" }}>
              What was folded away.
            </p>
          </OpenRow>
        </Block>
        <Block title="Small block" count={2} small>
          <ToggleRow
            label="Toggle row"
            desc="For a side panel."
            active={on}
            onToggle={() => setOn((o) => !o)}
          />
          <div className="ui-row">
            <RowInfo label="Row with a control" />
            <Button size="regular">Open</Button>
          </div>
        </Block>
      </Part>

      <Part title="Lists in parts">
        <FoldHeading
          label="Fold heading"
          mark={<PinIcon size="regular" />}
          count={3}
          open={open}
          onToggle={() => setOpen((o) => !o)}
        />
        <Timeline>
          {["Today", "Yesterday"].map((day) => (
            <TimelineDay
              key={day}
              label={day}
              note="Its date"
              count={2}
              open={open}
              onToggle={() => setOpen((o) => !o)}
            >
              <p className="ui-row-desc" style={{ margin: 0 }}>
                The cards of that day.
              </p>
            </TimelineDay>
          ))}
        </Timeline>
      </Part>
    </>
  );
};

const Theme: React.FC<{ theme: "dark" | "light" }> = ({ theme }) => (
  <main className="gal-theme" data-theme={theme}>
    <h1>{theme === "dark" ? "Dark" : "Light"}</h1>
    <Part title="Colors">
      <div className="gal-grid">
        {COLOURS.map((n) => (
          <div key={n} className="gal-swatch">
            <i style={{ background: `var(${n})` }} />
            <Name name={n} plain />
          </div>
        ))}
      </div>
    </Part>
    <Part title="Text">
      {FONTS.map((n) => (
        <div className="gal-row" key={n}>
          <Name name={n} />
          <span style={{ fontSize: `var(${n})` }}>Copied to Studio</span>
        </div>
      ))}
      {WEIGHTS.map((n) => (
        <div className="gal-row" key={n}>
          <Name name={n} />
          <span style={{ fontWeight: `var(${n})` }}>Copied to Studio</span>
        </div>
      ))}
      {FAMILIES.map((n) => (
        <div className="gal-row" key={n}>
          <Name name={n} plain />
          <span style={{ fontFamily: `var(${n})` }}>Copied to Studio</span>
        </div>
      ))}
    </Part>
    <Part title="Icons">
      <div className="gal-line">
        {(Object.keys(ICON_SIZES) as IconSize[]).map((size) => (
          <span className="gal-shape" key={size}>
            <EditIcon size={size} />
            <code className="gal-name">
              {size}
              <span>{ICON_SIZES[size]}px</span>
            </code>
          </span>
        ))}
      </div>
    </Part>
    <Part title="Corners and shadows">
      <div className="gal-line">
        {CORNERS.map((n) => (
          <span className="gal-shape" key={n}>
            <i style={{ borderRadius: `var(${n})` }} />
            <Name name={n} />
          </span>
        ))}
        {SHADOWS.map((n) => (
          <span className="gal-shape" key={n}>
            <i style={{ borderRadius: "var(--radius-regular)", boxShadow: `var(${n})` }} />
            <Name name={n} plain />
          </span>
        ))}
      </div>
    </Part>
    <Part title="Heights">
      <div className="gal-line">
        {HEIGHTS.map((n) => (
          <span className="gal-height" key={n} style={{ height: `var(${n})` }}>
            <Name name={n} />
          </span>
        ))}
      </div>
    </Part>
    <Part title="Space between buttons">
      <div className="gal-line">
        {GAPS.map((n) => (
          <span className="gal-shape" key={n}>
            <span style={{ display: "flex", gap: `var(${n})` }}>
              <i style={{ borderRadius: "var(--radius-regular)" }} />
              <i style={{ borderRadius: "var(--radius-regular)" }} />
            </span>
            <Name name={n} />
          </span>
        ))}
      </div>
    </Part>
    <Part title="Motion">
      {/* Every pair shows itself when the pointer is on this part. */}
      <div className="gal-motion">
        {SPEEDS.map((n) => (
          <div className="gal-row" key={n}>
            <Name name={n} />
            <i style={{ transition: `transform var(${n}) var(--ease-move)` }} />
          </div>
        ))}
        {EASES.map((n) => (
          <div className="gal-row" key={n}>
            <Name name={n} plain />
            <i style={{ transition: `transform var(--speed-slow) var(${n})` }} />
          </div>
        ))}
      </div>
    </Part>
    <Controls />
  </main>
);

ReactDOM.createRoot(document.getElementById("root")!).render(
  <div className="gal">
    <Theme theme="dark" />
    <Theme theme="light" />
  </div>,
);
