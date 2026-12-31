# RoverTools' Orange Copy Paste - Design System

The named colors, sizes and shared controls the app is drawn with, what each one is for, and the look that has been settled.

**Owns:** when to use which color, size or control, the design choices already made and the ones already rejected, and which screens have not moved to the shared controls yet.
**Not here:** the values. Colors, sizes and timings are in [`src/design/tokens.css`](../src/design/tokens.css), icon sizes in [`src/materialIcon.tsx`](../src/materialIcon.tsx). How the screens work is in [`architecture.md`](architecture.md), and the rules for text on screen are in the root [`docs/writing-docs.md`](../../docs/writing-docs.md).

---

## 1. Where it lives

| File | Holds |
|---|---|
| `src/design/tokens.css` | Every named color, size and timing, for both themes. Each window imports it first |
| `src/design/controls.css` | How the shared controls look. Their classes start with `ui-` |
| `src/design/Button.tsx`, `Fields.tsx`, `Rows.tsx` | The shared controls |
| `src/design/gallery.html` | A page that shows all of it in both themes. Development only |
| `scripts/design-check.mjs` | The check in section 6 |

The gallery reads the names out of `tokens.css`, so a new name shows up in it by itself. A new control has to be added to `Gallery.tsx`.

---

## 2. Colors

| Name | For |
|---|---|
| `--bg` | The page behind everything |
| `--surface`, `--surface-hover` | A card, tile or panel on the page |
| `--sidebar-bg` | The Groups side panels, and the sidebar in dark. The sidebar sets its own in light |
| `--border`, `--border-light` | A line between things, and a stronger one |
| `--text`, `--text-secondary`, `--text-muted` | Names and content, then descriptions, then what can be missed |
| `--fill`, `--fill-hover` | A control at rest. See-through, so it shows on the page, a panel and a card |
| `--tint` | A block of code or a quote inside text |
| `--accent`, `--accent-hover` | What is selected or switched on, and links to act on |
| `--accent-dim`, `--accent-dim-strong` | A quiet accent background |
| `--accent-ink` | Text and icons on solid accent |
| `--on-color` | Text and icons on any other solid color |
| `--danger`, `--danger-dim` | Deleting, and what cannot be undone |
| `--success`, `--success-dim` | Something worked |
| `--secret` | Secret entries |
| `--clip-glow` | The edge of the entry that is on the clipboard |
| `--sb-rail` | The track of a scrollbar |
| `--shadow-sm`, `--shadow` | A raised card, and a popup or menu |
| `--focus-ring`, `--focus-ring-soft` | The control the keyboard is on, and a field being typed in |

These hues keep one meaning and are the same in both themes:

| Name | For |
|---|---|
| `--green` | Online, synced |
| `--amber` | Offline, waiting, changed from the default |
| `--red` | An error state, and the video kind |
| `--gray` | Signed out, not online |
| `--blue` | Syncing |
| `--emerald` | The link kind |
| `--yellow` | The Saved label |

Three sets of colors are data, not theme, and stay where they are: the colors a person picks for labels and groups (`src/looks.ts`), the note editor's text and highlight colors, and the brand logos.

---

## 3. Sizes and motion

### Text

| Name | For |
|---|---|
| `--font-tiny` | A count in a badge |
| `--font-small` | Chips, and small headings in capitals |
| `--font-note` | Times, hints and keyboard keys |
| `--font-regular` | Entry text, menus, small buttons |
| `--font-large` | Body text, buttons, fields, descriptions |
| `--font-xlarge` | The name of a row or a card, and list items |
| `--font-heading` | The heading of a notice |
| `--font-title` | The title of a page |

| Name | For |
|---|---|
| `--weight-regular`, `--weight-medium` | Running text, then text on a control |
| `--weight-strong`, `--weight-bold` | Names, then titles and counts |
| `--family-ui`, `--family-mono` | The app's own text, then text that is copied exactly |

The text inside a note keeps its own sizes, which follow the editor's zoom.

### Corners

| Name | For |
|---|---|
| `--radius-tiny` | Checkboxes, bars, the inner corners of joined tiles |
| `--radius-small` | Small buttons, chips, menu items |
| `--radius-regular` | Buttons, fields, the top bar |
| `--radius-large` | Items of a list, notices |
| `--radius-xlarge` | Cards and popups |
| `--radius-tile` | The outer corners of a block of joined tiles |
| `--radius-full` | Pills |

### Heights

| Name | For |
|---|---|
| `--control-small` | An icon button on a card or in a corner |
| `--control-regular` | The top bar, toolbars, popup buttons |
| `--control-large` | Buttons and fields on a settings row, and the search of the paste popup |
| `--control-xlarge` | The section list and search of Settings |
| `--chip-h` | Every chip on a card |

### Motion

| Name | For |
|---|---|
| `--speed-fast` | A color under the pointer, a menu opening |
| `--speed-regular` | Something small that appears or moves |
| `--speed-slow` | Something that slides or unfolds |
| `--ease-out` | Arriving |
| `--ease-move` | Sliding from one place to another |
| `--ease-spring` | A small bounce, for a switch or a pressed icon |

An animation of 0.3 seconds or more, and one that repeats, sets its own time.

### Icons

Icon sizes are names too: `ICON_SIZES` in `src/materialIcon.tsx` lists them with what each is for.

---

## 4. Controls

| Control | For |
|---|---|
| `Button` | A button with words. `kind` is `fill` (the usual one), `primary` (the one thing a form is there to do), `quiet` (beside a louder one) or `danger` |
| `IconButton` | A button that is only an icon. Its `label` is also its tooltip, and it is `quiet` unless given another `kind` |
| `TextField` | One line of text. `mono` for keys and addresses |
| `Checkbox` | Ticking items in a list or a form |
| `Segmented` | One choice out of two or three, all in view. `size` is `regular` or `large` |
| `Select` | One choice out of a longer list |
| `Block` | Joined tiles that belong together, under a heading. `small` is for a side panel |
| `ToggleRow` | An on/off setting. The whole row is the switch |
| `SubToggle` | A part of what a `ToggleRow` covers. Folds away while that is off |
| `RowInfo` | The name and description of a row that holds another control |

`Button` and `IconButton` take a `size` of `small`, `regular` or `large`, which are the heights in section 3.

---

## 5. Settled choices

These were tried, compared and decided. A change to one of them is the user's call.

| Part | Decided | Rejected |
|---|---|---|
| Accent | One orange, the same in both themes, for what is selected | A second orange. Orange as a background for areas of the screen |
| Light theme | White raised cards on a light gray page | Tinted pages, colored panels |
| Top bar | Gently rounded square buttons, one gray for icons at rest, solid orange when selected | Very rounded buttons. A taller bar |
| Sidebar | Color tiles with filled icons, solid orange when selected, no shadow | One color for all icons |
| Icons | Rounded Material icons for buttons and menus. Cards and their chips keep the older line icons, and the older pin is used everywhere | A light bulb icon |
| Settings | Two panes, one column of rows, a switch close to its label | Two columns of rows. Chips in place of switches or rows |
| Notifications | Joined tiles with a large soft icon in the corner. Marked read only when the user says so | Blue or mustard icons, borders, badges behind icons, marking read on open |

---

## 6. The check

`bun run design:check` reads every style and component file. `bun run build` runs it first, so a build stops when it fails. It refuses:

- a text size, weight, font, corner or speed that is a number and not a name
- a name that is not defined
- a color written by hand, beyond the number each file had when the check was added

Those older colors are counted per file in `scripts/design-leftover-colors.json`. It does not check heights, or spacing between things.

A line that has to be an exception carries a comment with `design-ok:` and the reason, on the line or on the one above it.

---

## 7. Change the design

### Change a color or size everywhere

1. Change it in `src/design/tokens.css`. A color has a dark and a light value.
2. Start the app with `bun run dev` and open `http://localhost:1420/src/design/gallery.html`. Both themes show the new value.
3. Look at the screens that use it.

The heights of the paste popup are also numbers in `PastePopup.tsx` and `src-tauri/src/state/popup_state.rs`, and those of the copy popup in `CopyPopup.tsx`. Change them when text or controls in a popup change height.

### Add a name or a control

1. Look in the gallery for one that already fits.
2. Add the name to `tokens.css`, or the control to `src/design/` and to `Gallery.tsx`.
3. Add it to its table on this page.

### Remove older colors

1. Replace them with names.
2. Run `bun run design:check --update`. The file's allowed number goes down.

---

## 8. Not on the shared controls yet

Every screen uses the named colors and sizes. Settings, Account and Groups use the shared controls. These still draw their own buttons, fields, checkboxes or switches:

| Part | Classes |
|---|---|
| Filter panel of Clipboard, and the sharing rules of Groups | `cs-seg-btn` |
| Clipboard | `cv-btn`, `gm-add-btn`, `gm-add-input`, `entry-card-checkbox` |
| Notes | `vt-btn`, `ns-link-insert-btn`, `ns-picker-input`, `ns-card-checkbox` |
| Notifications | `ntf-btn`, `ntf-corner-btn`, `ntf-head-btn` |
| Dialogs, account card, toasts | `cdd-btn`, `cdd-check`, `sbacct-pop-btn`, `toast-action-btn` |
| Popups | `popup-picker-check`, `popup-picker-input` |

The sidebar, the top bar, the note editor's toolbar and the comment box have controls of their own by design.

---

Next: how each screen works is in [`architecture.md`](architecture.md), and past regressions are in [`bugfix-history.md`](bugfix-history.md).
