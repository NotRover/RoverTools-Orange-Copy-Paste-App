# RoverTools' Orange Copy Paste - Design System

The named colors, sizes and shared controls the app is drawn with, what each one is for, and the look that has been settled.

**Owns:** when to use which color, size or control, the design choices already made and the ones already rejected, and which parts keep controls of their own.
**Not here:** the values. Colors, sizes and timings are in [`src/design/tokens.css`](../src/design/tokens.css), icon sizes in [`src/materialIcon.tsx`](../src/materialIcon.tsx). How the screens work is in [`architecture.md`](architecture.md), and the rules for text on screen are in the root [`docs/writing-docs.md`](../../docs/writing-docs.md).

---

## 1. Where it lives

| File | Holds |
|---|---|
| `src/design/tokens.css` | Every named color, size and timing, for both themes. Each window imports it first |
| `src/design/controls.css` | How the shared controls look. Their classes start with `ui-` |
| `src/design/floating.css` | How everything that opens over the page looks: menus, popovers, dialogs, toasts |
| `src/design/panel.css` | What is in a panel with more in it than a menu (filters, labels, the account card): its head, its orange headings, and blocks of joined tiles |
| `src/design/timeline.css` | How a list cut into days or sections looks: the line over each part, and the rail |
| `src/design/Button.tsx`, `Fields.tsx`, `Info.tsx`, `Menu.tsx`, `Rows.tsx`, `Timeline.tsx` | The shared controls |
| `src/design/gallery.html` | A page that shows all of it in both themes. Development only |
| `scripts/design-check.mjs` | The check in section 6 |

The gallery reads the names out of `tokens.css`, so a new name shows up in it by itself. A new control has to be added to `Gallery.tsx`.

---

## 2. Colors

| Name | For |
|---|---|
| `--bg` | The page behind everything |
| `--surface`, `--surface-hover` | A tile or panel on the page |
| `--card`, `--card-hover` | An entry or a note in a list |
| `--surface-raised` | A control that is a tile of its own on the page, such as the buttons of the top bar |
| `--tile` | The surface of something that floats over the page, such as a menu |
| `--panel` | The same for a panel of joined tiles (`ui-panel`): filters, labels and the account card. Darker than a menu, so its tiles stand out |
| `--toast`, `--toast-text`, `--toast-danger` | A toast, its words, and the icon of one that says what went wrong. The colors of the other theme |
| `--sidebar-bg` | The Groups side panels |
| `--frame` | The sidebar and the title bar, one surface around the page |
| `--border`, `--border-light` | A line between things, and a stronger one |
| `--text`, `--text-secondary`, `--text-muted` | Names and content, then descriptions, then what can be missed |
| `--fill`, `--fill-hover` | A control at rest. See-through, so it shows on the page, a panel and a card |
| `--tint` | A block of code or a quote inside text |
| `--accent`, `--accent-hover` | What is selected or switched on, and links to act on |
| `--accent-dim`, `--accent-dim-strong` | A quiet accent background |
| `--accent-ink` | Text and icons on solid accent |
| `--on-color` | Text and icons on any other solid color |
| `--amber-text` | A warning in words, dark enough to read on white |
| `--danger`, `--danger-dim` | Deleting, and what cannot be undone. The pale one is for a menu item under the pointer |
| `--danger-fill`, `--danger-fill-hover`, `--danger-ink` | A button that deletes: its background, the same under the pointer, and its words and icon |
| `--success`, `--success-dim` | Something worked |
| `--secret` | Secret entries |
| `--selected-glow` | The fade on a selected card, from its left edge |
| `--sb-rail` | The track of a scrollbar, seen under the pointer |
| `--sb-thumb`, `--sb-thumb-hover` | A scrollbar, and the same under the pointer |
| `--shadow-sm`, `--shadow` | A raised card, and around the notifications. The copy and paste popups take `--shadow-sm`: their window is only 6px larger than they are, and a wider shadow is cut off into a square |
| `--shadow-float` | Around a menu, popover, dialog, toast or tooltip |
| `--shadow-edge` | Under a button or tile that stands on the page. Nothing at its sides, so the gap in a joined block stays the color of the page |
| `--focus-ring`, `--focus-ring-soft` | The control the keyboard is on |
| `--field-active` | The line on the inner edge of a field being typed in |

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
| `--font-small` | Small chips, and small headings in capitals |
| `--font-note` | The chips and time of a card, hints and keyboard keys |
| `--font-regular` | Code and addresses on a card, menus, small buttons |
| `--font-large` | Body text, buttons, fields, descriptions, and the code and the addresses on an entry card |
| `--font-xlarge` | The name of a row or a card, list items, and the text of an entry card |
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
| `--radius-tiny` | Checkboxes, bars, the inner corners of joined tiles on the page |
| `--radius-small` | Small buttons, chips, menu items |
| `--radius-regular` | Buttons, fields, the top bar |
| `--radius-large` | Items of a list, notices |
| `--radius-xlarge` | Cards |
| `--radius-tile` | The outer corners of a block of joined tiles |
| `--radius-popup` | The copy and the paste popup, around their tiles |
| `--radius-full` | Pills |

### Heights

| Name | For |
|---|---|
| `--control-small` | An icon button on a card or in a corner |
| `--control-regular` | The top bar, toolbars, popup buttons |
| `--control-large` | Buttons and fields on a settings row |
| `--titlebar-height` | The title bar of the main window |
| `--control-xlarge` | The section list and search of Settings |
| `--chip-h` | Every chip on a card |

### Space between buttons

| Name | For |
|---|---|
| `--gap-joined` | Between the parts of one block: joined buttons, an icon switch, tiles |
| `--gap-blocks` | Between two blocks: in the top bar, over an opened note or entry, and in the popups |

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

The icon of an item type (text, image, secret and so on) comes from `TypeIcon` in `src/components/entry-types/EntryTypePill.tsx`, so a type looks the same on cards, in filters, in the popups and on the Account screen.

---

## 4. Controls

| Control | For |
|---|---|
| `Button` | A button with words. `kind` is `fill` (the usual one), `primary` (the one thing a form is there to do), `quiet` (beside a louder one), `danger` or `done` (just after it worked, such as "Copied"). `aria-pressed` marks one that is on, `aria-haspopup` with `aria-expanded` one whose menu is open |
| `IconButton` | A button that is only an icon. Its `label` is also its tooltip, and it is `quiet` unless given another `kind` |
| `JoinedButtons` | Buttons that belong together, as one block split by thin gaps, rounded only at its outer ends. Leave `--gap-blocks` between two blocks |
| `TextField` | One line of text. `mono` for keys and addresses. `aria-invalid` gives it a red border |
| `SearchField` | A box that filters what is under it. Escape or its cross empties it. `xlarge` on a full screen, `large` in a side panel |
| `Checkbox` | Ticking items in a list or a form |
| `CheckMark` | The same box on a card or row that takes the click itself |
| `Segmented` | One choice out of two to four, all in view, as joined tiles with the accent sliding to the chosen one. Use `small` where each choice is as wide as its words |
| `IconSwitch` | The same as icons, in joined squares. For a layout or a kind of item |
| `Select` | One choice out of a longer list |
| `Block` | Joined tiles that belong together, under a heading, with a `count` beside it where one helps. `small` is for a side panel |
| `ToggleRow` | An on/off setting. The whole row is the switch |
| `SubToggle` | A part of what a `ToggleRow` covers. Folds away while that is off |
| `OpenRow` | A row that opens to show more under it, such as a device. Rows with the same `name` close each other. `value` stands at the end, such as a total |
| `IconTile` | The gray square an icon stands on at the start of a row |
| `RowInfo` | The name and description of a row that holds another control. `synced`, here and on `ToggleRow`, puts a gray cloud after the name of a setting that syncs. Every synced setting drawn as a row has one; the list is in [`architecture.md`](architecture.md), "Settings Sync". The Manage Labels popup has none, by choice |
| `InfoButton` | The small "?" beside a name that needs explaining. Pointing at it, pressing it or reaching it with the keyboard opens a card with a title and one or two short sentences, and a `picture` above them where one helps. It goes beside a row that is a button, not inside it |
| `MenuTile` | One part of a right-click menu, inside an element with `ui-float-tiles`. A popup that is not split has `ui-float` and `ui-float-tile` on the element placed on the page |
| `MenuItem` | A row in a `MenuTile`. `chosen` is the one picked from a list and is solid orange. `on` is one of several that are on, in its own `hue`. `danger` is red. `end` holds a count or an arrow. Use `aria-disabled` with a tooltip that says why, not `disabled` |
| `FoldHeading` | The line over a part of a list, which opens and closes it, such as Pinned in Notes. `mark` is the icon in front, `note` the words after the name, and `count` shows while it is closed |
| `Timeline`, `TimelineDay` | A list of cards by day on a rail, as on Clipboard and Groups. Each day has a `FoldHeading` with a ring for its `mark` |
| `TilePicture` | A picture for an `InfoButton`: item types as tiles in their own colors, in one group or in two that differ |

`Button`, `IconButton`, `TextField` and `Segmented` take a `size` of `small`, `regular` or `large`, which are the heights in section 3.

---

## 5. Settled choices

These were tried, compared and decided. A change to one of them is the user's call.

| Part | Decided | Rejected |
|---|---|---|
| Accent | One orange, the same in both themes, for what is selected | A second orange. Orange as a background for areas of the screen |
| Light theme | White raised cards on a light gray page | Tinted pages, colored panels |
| Top bar | The same on Clipboard, Notes and Groups: buttons that belong together are joined (sort and filter, the layouts, select and labels), with the red clear button alone at the end. Gently rounded, a step lighter than the cards in place of borders, with a soft shadow, one gray for icons at rest, solid orange for the chosen layout | Very rounded buttons. A taller bar. Separate bordered buttons with divider lines |
| Sidebar | Color tiles of 36px with filled icons of 24px, solid orange when selected, no shadow. A short, soft bar with round ends lies under the app's icon | One color for all icons. A thin line under the app's icon |
| Scrollbars | The same everywhere: a slim gray bar with round ends, clear on any background. Under the pointer it gets thicker and stronger, on a rail | A bar that is hard to see |
| Back to top | An orange squircle with an arrow and its name, over the corner of a list of entries or notes, once it is scrolled down by more than its height. On Clipboard it is above the counter | A gray round button with only an arrow |
| Title bar | One surface with the sidebar, with no line between them. It is thin, and the page lies in the corner between the two with its own corner rounded. The window buttons light up as rounded squares, the close button in red | A bar with a line under it. Square window buttons that touch. A taller bar |
| Icons | Rounded Material icons for buttons, menus and item types. The states at the bottom right of a card, such as synced or shared, keep their own shapes from `cardIcons.tsx`, filled and in full color, with the tick or arrow cut out of the middle. The older pin is used everywhere, one step larger beside the time | Line icons for item types or card states. The Material cloud, share and shield for card states. Ticks on the corner of a state icon. A light bulb icon |
| A choice out of a few | Joined tiles, the chosen one solid orange | A pale orange pill that slides in a gray box |
| Field | A quiet fill and no outline at rest. While it is typed in, one thin, soft accent line follows its rounded corners, its icon and cursor are in the accent, and its fill stays as it is. Red line when what is in it is wrong | A glow around it. A tint inside it. A thick line in the full accent. A gray outline at rest |
| Hover | A fill under the pointer stays inside the rounded corners around it | A square fill in a rounded tile |
| Settings | Two panes in the same widths as Account, one column of rows, a switch close to its label. A shortcut has the word Change beside its keys. The layout of a popup is picked with the popup itself shown under the choice. Under Detect secrets and keys automatically, a short list that opens in place, with the fields to add one always in view below it. The data and log folders are a row each, with the path under the name and Change and Open as joined buttons. A move shows its progress in the row | Two columns of rows. An Edit button, or a list to open first, before something can be added. Chips in place of switches or rows |
| Account | A column that stays in view, with the profile over the item counts, and one column of rows beside it. The counts are two rows, This device and Cloud, each with an icon and its total, and one at a time opens. In the open one is a plain ring in the type colors with slightly rounded pieces and the total in the middle, and a row per type beside it that has the type's icon. Pointing at a type fades the rest of the ring. One switch for automatic sync. Remove from cloud is last in its block, and Sign out has a block of its own at the bottom. The count of items that did not sync is in the first row of their list, beside its buttons, not under the profile. Under it, each reason is a row that opens like a device does, and shows every item as the same small tile: the picture of an image, or the icon and name of anything else. An open row does not fill on hover, only its arrow brightens. Refresh is an icon in the corner of the profile. A "?" beside Storage and Items explains them, without a picture for now | Two panes like Settings, an overview list, status tiles. A switch between This device and Cloud above the ring. A bar of the counts. Refresh and Sign out as wide buttons under the profile. File names in place of the pictures, or a Show button for them. A line of explanation under each limit, or an "i" in place of the "?". Icons, a second shade or growing pieces on the ring |
| Groups | The feed in the middle, and a column on each side made of small blocks under headings, like the rows of Account. On the left: a search for groups and people, quick filters under it, then the active groups and the quiet ones. At the end are rows that open in place, one at a time: Invites, with a count, which also holds requests to join and is there only while something waits, Create a group, and Join a group. Create holds the name, color and icon. The groups fold away while it is open, so that it covers nothing, and only its icons scroll. Once made, the same row offers the ways to invite people. With no group open, the middle has a heading, a line of text and the groups as rows. With no groups at all there is no left column: its rows are in the middle, and forms open there. A group is a tile with its icon, name, item count and the faces of its members, and a crown on one you own. The open group has its name in the accent, on a light tint of it, and keeps the color of its icon; a group shrinks a little while it is pressed. On the right, a tile first: the icon in a large circle, the name, and how many members there are and are online. Under them is a bar of the item types in the group and a line with a count per type, which are gone when the group is empty. The smallest counts that do not fit on the line are behind a "+N". Pointing at a type fades the others. Then People, Invite, Items and New members, all in view. What Share new items out covers unfolds under its switch as three lines without headings: clipboard, notes or both as the icon buttons of the top bar, the item types as small icons in their own colors, and the labels. A press on one of the last two unfolds chips to choose from under it, colored while they are on, and folds the other. Then a row to leave or delete the group in a block of its own at the bottom, like Sign out on Account. What is done to a person is in the "..." menu of their row | Rows with icon tiles that open and close on the right. Groups without a tile of their own. A popup for invites, or invites always open above the groups. The open group tinted with its own color, on a gray, all solid accent, or with its icon on solid accent. A ring of item types around the icon of the group. An icon on a tinted square above an empty screen, and an empty left column. One form with a switch between Create and Join, Create on a page of its own, and settings of a group in its form. Leave and Delete in a menu. For what is shared: checkboxes, tiles, chips always in view, floating lists, and anything without icons or colors |
| Note editor | Joined tiles: the name with its labels and facts on the line under it, and every action as a small button on its own surface, in three joined groups (Labels, Pin and Export; zoom and full screen; Delete alone at the end), with a word on all but the view buttons while there is room, then a tile for each kind of tool, then the page. Each kind keeps its own color and its small label above the icons. The line count is at the bottom of the page tile. Full screen is a column 920 pixels wide in the middle of the window. The tools stay on one row at the usual width, and in two rows of three when the editor is narrow | Divider lines between the parts. The labels beside the buttons. Actions behind three dots, or without a surface. A page and tools as wide as a full screen window. The line count outside the tiles. All tools in one gray. Tools that float over the page. The less used tools in one Insert menu |
| Opened item | A clipboard entry has the tiles of the note editor, without a title: on the first line its type, its labels and where it is (in the clipboard, in a group, synced), all as chips, with the name of a picture, the date, the age and the counts on a second line under them, then the actions, then the page. Copy is first and the only one in orange, then Labels, Pin, Save and Share in view, then how it is shown, then Delete alone at the end. Only marking as a secret, renaming a secret and the cloud are behind the "...". An item opened in Groups is the same, with the actions it allows and Comment after Copy. Its chips say "Shared" or "Received", and who it came from with their picture | A bar with a divider line, and a row of chips under it. The chips, the name or the date at the bottom of the page. The type or the name as a large title. Everything on one line. Every action but Copy behind the "..." |
| Entry and note cards | No outline at rest: a surface a step lighter than the page, which grows by a few pixels under the pointer, and also brightens in dark and gets a deeper shadow in light. Each kind has its own look. Text is in the font of the app, code in a darker box with its columns kept, a link as an icon tile with the site and the full address under it, and files as joined rows. A picture lies in the card with the same gap on each side as text has, and only its chips under it. Chips keep their colors, the age is gray, and a pinned card has the orange pin by its age. A small red bin is in the corner of the card under the pointer. The entry on the clipboard has a thin orange edge, and a selected card an orange fade from the left | An outline. A card that lifts under the pointer. A "Pinned" chip beside the pin. The name of a picture under it. Chips and name over the picture. A picture from edge to edge. Only the site and a shortened path of a link |
| Days and sections of a list | The same on Clipboard, Groups and Notes: the name in the accent, which starts where the cards do, its date in gray, a small arrow, and a hairline over the rest of the row. The days hang on a thin orange rail, with a ring for each, and the cards are as far from the rail as from the line over them. A closed day shows its count on a small tinted square. There is more space above a name than under it | A rail or a line of 2 pixels or more. Date tiles, bars of joined tiles, a wavy line or a name in the middle. A solid dot or a rounded square in place of the ring. A gray rail |
| Title of a note on its card | The name of the note. A note without one takes its first line, when that is plain text and not long, and the text under it starts from the next line, so nothing is there twice. A note that starts with a picture, a list or a long paragraph has no title | The first line as the title and again in the text. All of the text run together as one cut line |
| Text of a note | Soft blocks with no outline. A checklist, a table and the cards of files and clipboard items are joined tiles as wide as the text, and the head of a table is in a light orange tint. A callout has its icon on a small tile, a quote a short orange bar with round ends, and code a darker box. A highlight always has dark text. On a card the same blocks are smaller, and a checklist is plain lines | An outline around each block. A picture on top of the card, with a bar for how much of a checklist is done. A header and a box around the text |
| Small parts in a note | A chip has the height and corners of a chip on a card, and lines with chips are far enough apart that they never touch. What can be done with a table or a picture is in one small floating bar with plain buttons, and the bar of a table stays inside the page. The preview of a chip and the menus are the surface of every other menu. Colors are the round ones of a label, with a tick on the one in use. What is selected has one thin orange line on its edge | Buttons beside a table, which covered the sidebar. Lines between buttons. A dashed outline for a removed item. Colored dots for the kinds of callout. A glow around what is selected |
| Filter strip | Under the top bar while a filter is on: how many items are left, which filters, and Clear, as joined tiles as tall as the buttons of the top bar. The selection bar has the same height on the same line, and the strip goes under it when there is no room for both | One bordered box with small gray text. Taller bars |
| Count of the history | Joined tiles that float over the bottom right of the entries list, and only there: the icon of a type in its color with its count, then how many are pinned and saved, then the total. The types are those of the filter panel. With a filter or a search on, all of them count only what is left, and the total says "566 of 3,802". A count of zero is left out | A bordered pill of gray words with dots between them. Showing it over an opened item. Only the total, with the rest on hover. How many were copied today |
| Age of an item | Two short units and no "ago": 3y 2m, 1m 2d, 4d 6h, 2h 5min, and "just now" under a minute. A unit that is zero is left out. Its tooltip has the full date and time, such as "Copied Friday, January 1, 2027 at 3:20 PM". In a group the age counts from when the item was shared, and the tooltip has two lines: when it was copied or created, and when it was shared | Days alone, such as 124d. Words, such as 4 months ago |
| Filter panel | The same on Clipboard, Notes and Groups: accent headings over blocks of joined tiles, as in Settings, in two columns whose sections start level. Everything pressed in it has one height. A switch that is on is tinted, and with none on everything shows. The date alone is a row of joined choices. How many items are left, Clear and the way out stay in its head | A row that starts with Any and does not say any of what. Columns that start their sections at different heights. A column of groups as long as the list of them |
| Account card | Opens when the pointer rests on the picture in the sidebar. The person comes first, as a tile that opens the Account screen, joined to one line that says how syncing stands, with Retry on it when the server is out of reach. Under it are the devices, this one first, each with its system's logo and its signal, four rows at most, then Items and Storage as two tiles side by side with a bar each, amber when nearly full | Plain lists of text on one surface. A line at the foot that says to click. The last sync as an icon beside the name |
| Labels card | The head and orange headings of the filter panel. The labels a person made come first, as tiles in their own colors, two to a line, each with its icon, name and number of items, and a press opens it. New label is the last tile, or a button under the list once it scrolls. The built-in ones are three joined rows at the end, which do nothing when pressed. New label and an opened label are a page in the same card: name, color and icon together, with the icon beside the name showing the choice | Both kinds in one list. The built-in ones as tiles. Each of a person's own on a row, with its icon on a tinted square. Theirs as small chips. A name field that is always there, with the look only after a label exists |
| Icon and color picker | Opens on All, with the name of each topic above its icons. Three more filters, Work, Life and Signs, hold all of them between them, and a search looks in all. For a group it takes the place of the settings, with Cancel and Save always in view under it, and the header shows the choice before it is saved | A picker without a way back, or one that saves on every press for a group. All icons in one grid without topic names. A filter for each topic. Pages of icons with arrows instead of scrolling |
| Popups | Picked in Settings: Tiles, Preview on top or Cards, and for copy also Compact. Copy starts on Tiles and paste on Cards. White tiles and buttons on the light ground. They open and react at once. Entries stand apart with a small gap. The selected one grows by about 2px, has the light orange tint and orange name of an open group, and keeps its shape. The number keys stay a quiet gray, on a card at the left of its bottom line. Pin, Copy and Delete are one joined group, and on a card they take the place of the type and the age. A picture on a card fills it down to one slim line, and in a row of Tiles it is as tall as the row. Ten number keys, unless the keyboard controls are off | One layout for everybody. A setting for how many number keys. A wide band under pictures. A darker gray ground. A dull, brownish red for Delete. A gray shade, an orange outline, or a shadow with rounder corners on the selected entry. Entries that touch. A handle to drag them by. A bar at the bottom with the buttons of the card under the pointer, and type filters, in Cards. An orange number on the selected entry. Compact for the paste popup |
| Reminder popup | The surface of the copy and paste popups, at the bottom center of the screen: the question over the link, a yellow note, the times as buttons, and two wide buttons at the bottom. It does not take the keyboard, and closes by itself after six seconds, with a thin bar for the time left, unless it is being used | A popup in the bottom right corner or the middle of the screen |
| What opens over the page | Menus, popovers, dialogs and tooltips are one plain surface with no border, raised by one soft shadow. Space and headings keep the parts of a panel apart, not lines. Only a right-click menu is split, by a hairline between kinds of action, with Delete alone at the end. Only the selection bar and toasts are joined tiles with open gaps. The selection bar is as the top bar above it: the count, the quick actions, what opens a list, Delete, and the way out. The fill under the pointer stays inside the surface | A row of large buttons on top of the menu. Lines between actions, with a highlight from edge to edge. An icon on a colored square in every row. Borders around menus. Joined tiles with gaps that show what is behind, in any other popup. A line under a search box or a heading |
| Guide | The panes of Settings with a narrower list. A topic opens with one line and two or three short facts. Then one card per step: a screenshot with an even 6px edge, a number, a short title and one to three sentences. An orange outline shows where to click: it lies on the edge of its target and follows its corners. A popup is pictured alone on the color of the page. The keys of a popup are rows after the steps, and every topic ends with More things you can do: a row for each smaller feature, with no picture. The words are plain and short, and buttons are named as the app names them | A page that only lists shortcuts. A made-up window behind a popup. An outline with a glow, or with space around its target |
| Walkthrough | A video in a dialog, with its parts as a list beside it. It waits for Play. The captions are in the video and name no keys, since those differ between systems and users | Cards that point at one button after another |
| Windows installer | Two panes like Settings: the steps on the left, solid orange for the current one. The big logo in the middle and one wide button under it, which fills up while the app installs. One press installs, and Folders is a page of its own for who wants it. Colors follow the light or dark mode of Windows | One small card. A page like the website's. Pages to click through before the install |
| Startup splash | One card with no border, near black in dark mode: the logo inside a thin ring, the name, and one line on what it is doing. The ring turns while it checks, fills as an update downloads, and is green when the app is ready | Tips that change at every start. A card in the lighter gray of a menu. A dot in place of the ring |
| Toasts | One message at a time at the bottom middle, as joined tiles in the opposite color of the theme, so that it is seen over any card: its icon and words, then Undo in solid accent when the action can be taken back. The Undo tile drains as the time runs out, and a toast without it shows no timer. A long message goes on to a second line | A line along the bottom edge as the timer. The color of a card or a menu, which was lost among the cards. A ring around the icon. The whole toast in the color of its kind |
| Notifications | Joined tiles with a large soft icon in the corner. Unread ones are raised with a bold title and a dot, read ones sink into the panel with a gray title. Marked read only when the user says so | Blue or mustard icons, borders, badges behind icons, marking read on open |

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

The heights in `pastePopupView.css` are also added up in `paste_popup_size` in `src-tauri/src/state/popup_state.rs`. Change both when a part of the paste popup changes height. The copy popup measures itself.

### Add a name or a control

1. Look in the gallery for one that already fits.
2. Add the name to `tokens.css`, or the control to `src/design/` and to `Gallery.tsx`.
3. Add it to its table on this page.

### Remove older colors

1. Replace them with names.
2. Run `bun run design:check --update`. The file's allowed number goes down.

---

## 8. Parts with their own controls

Every screen and popup uses the shared controls for its buttons, fields, checkboxes and choices. These parts draw their own, because they do another job:

| Part | Why |
|---|---|
| Sidebar, title bar and top bar | Their look is settled in section 5 |
| The action tiles of the copy popup | A color per action |
| Chips and tabs | They filter, or name what an item has, and show a count or a label's color |
| List rows, group cards and the sections of Settings | The whole row is the button |
| Note editor toolbar, note title and comment box | They are part of writing |
| Pickers for a color, an icon or a shortcut | Each choice is a picture or a key |
| Video player | Its buttons lie on the video |
| Links in running text | They read as text |
| The Windows installer's window | It shows before WebView2 is known to be there, so it is drawn by Windows, with the same colors and sizes (`src-tauri/src/setup/pages.rs`) |
| The page shown when the app cannot draw itself | It has to work when styles do not load |

A new button, field or choice in one of these parts still starts from the shared controls.

---

Next: how each screen works is in [`architecture.md`](architecture.md), and past regressions are in [`bugfix-history.md`](bugfix-history.md).
