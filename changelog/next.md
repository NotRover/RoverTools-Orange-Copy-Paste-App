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

The app now opens on Windows PCs that are missing the WebView2 Runtime, mostly on Windows 10, and the sidebar and Groups screen get a cleaner look.

### Improved
- Group and label icons have a rounded, filled style. The icons you picked stay the same.
- The Groups button in the sidebar shows a small pile of your first three groups in their own soft colors, and springs when you click it open. With no groups it shows a plus. The sync dot stays in its corner.
- The theme, notifications and settings buttons in the sidebar use the same rounded icons, filled while their screen is open.
- On the Groups screen, a member who cannot read the group yet shows a quiet amber "waiting for key" label instead of a warning badge. It clears on its own once the key arrives.
- In the light theme, the selected group card stays white with an orange edge, and the owner's crown is filled gold so it reads at a glance.

### Fixed
- On Windows PCs without the Microsoft Edge WebView2 Runtime, the app closed as soon as it started. It now offers to download and install the runtime from Microsoft, and setup does the same. If there is no internet connection, or you would rather do it yourself, it shows a link to Microsoft's download page.
- If the app cannot start on Windows, it now shows the error and where its log file is, instead of closing without a word.
- A message from the Orange Copy Paste team now opens with its picture already in place, instead of the picture appearing a moment later.

### Internal
- Installer: Tauri's WebView2 step is off (webviewInstallMode skip), since its NSIS download plugin cannot fetch https; a post-install hook runs the app with --ensure-webview2 instead.
- The WebView2 bootstrapper is checked with WinVerifyTrust and must be signed by Microsoft Corporation before it runs.
- A startup panic hook writes failures before setup to app.log; pre-window dialogs are task dialogs with clickable links.
