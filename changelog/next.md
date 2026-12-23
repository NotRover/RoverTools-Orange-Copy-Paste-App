<!--
  Draft the next release's notes in changelog/next.md, with /update-changelog or by
  hand. Start with one or two plain sentences about what the release is for, then fill
  only the sections that apply and delete the empty ones.

  Rules (New / Improved / Fixed ship to users):
  - Substance is the point. One to three sentences per entry: what changed and why it
    helps the user. Not a one-line paraphrase of the commit subject.
  - Give every distinct user-facing change its own entry. Do not collapse a release
    into four lines; bigger releases get fuller notes.
  - Present tense, user perspective. End with a period. Describe the visible effect,
    not the code. No jargon, file names, or internal detail.
  - ASCII punctuation only. No em dashes, curly quotes, or the section sign. Write two
    sentences rather than joining with a dash.
  - feat -> New, perf or a refinement -> Improved, fix -> Fixed.

  Internal work (backend, MCP plumbing, refactors, CI, docs, dependency bumps) goes under
  ### Internal. It is KEPT here for the record but NOT shown to users: the release
  workflow drops the Internal section when it publishes the notes.

  On release the workflow publishes New/Improved/Fixed (minus this comment, the Internal
  section, and any empty section), then moves this file to
  changelog/<version>-<bump>-<channel>.md and opens a fresh next.md. An empty user-facing
  set fails a real release on purpose.
-->

This release is about memory and scrolling. Browsing a long history no longer makes the app use more and more memory.

### Improved
- Scrolling through a long history keeps memory about level. The app now holds only the cards near the part you are looking at, and lets go of the rest.
- Dragging the scrollbar is smoother in a long history. The list glides along with it instead of jumping, and the scrollbar stays under the pointer. Its handle is also longer, so it is easier to grab.
- Scrollbars show a rail while you point at them or drag them, so you can see how far they go.
- The sync status label in the bottom corner is gone. The cloud icon in the sidebar shows the same status.
- Cards keep their rounded corners as they scroll up to the top bar.
- Zooming into an image follows your mouse. Click a spot to zoom in on it, then move the mouse to look around, with no scrollbars. Click again to zoom back out. The mouse wheel and a trackpad pinch also zoom, at the point you are on.
- The Spaces screen opens complete. Cards no longer jump as it loads.
- The title bar names the screen you are on.
- Preferences changed while a device was offline now sync when it reconnects, in manual mode too.
- The last sync time now counts items synced live, and no longer resets when a sync fails. The Account screen keeps showing it while you are offline.
- The account card is shorter. The last sync is an icon beside your name, and this device fits on one line with a dot for the connection. Point at any of them to read what it means. The signal stays green up to 250 ms, and every device's delay is now measured the same way, so two computers on one network read alike.
- Switching between the light and dark theme is one smooth fade. Parts of the window no longer flash or change at different speeds.
- Scrolling fast shows cards instead of an empty list, and cards on screen stay in place as others load. An image shows a blurred preview until it has loaded.
- Cards show small copies of your images instead of the full-size files. The app makes them in the background after it starts. Opening an item still shows the original.
- On Windows, the app asks for less memory while it is hidden in the tray.

### Internal
- Card lists mount only nearby cards (VirtualColumns), used by the clipboard and Spaces screens.
- Images on cards come from a `thumb://` protocol backed by `thumbs/` in app data.
- Webviews start with arguments that bound Chromium's image and graphics caches.
- Lists are pinned with SteadyScroll during scrollbar drags and very fast flicks, so the compositor does not paint ahead of React.
