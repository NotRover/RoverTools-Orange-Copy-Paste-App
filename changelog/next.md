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

### New

- A new install opens with a short walkthrough video that shows how the app works, with a list of its parts to jump to. Watch it again at any time with **Watch the video** in the Guide.
- Copy a link, such as an Instagram, TikTok, Facebook or YouTube video, and a popup at the bottom center of the screen offers to remind you about it. Leave it alone and it closes after a few seconds. Pick a time and add a note about what it is. When the time comes, the popup brings the link back so you can open it, put it off or mark it done. To turn the popup off, go to Settings, under **Popups**.
- A new **Reminders** screen lists the links you want to come back to, with their notes. You can add any link there yourself, and change or delete a reminder.

### Improved

### Fixed

### Internal
