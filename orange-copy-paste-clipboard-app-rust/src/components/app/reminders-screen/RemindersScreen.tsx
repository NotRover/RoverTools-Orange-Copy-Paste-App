import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Reminder } from "../../../types";
import { formatWhen, isDue, MAX_NOTE, shortLink, timeChoices } from "../../../reminders";
import { isLinux } from "../../../platform";
import { userError } from "../../../userError";
import { usePendingRemovals } from "../../../hooks/pendingRemoval";
import { Button, IconButton } from "../../../design/Button";
import { TextField } from "../../../design/Fields";
import { Block, IconTile, RowInfo } from "../../../design/Rows";
import { AlarmIcon, CheckIcon, EditIcon, OpenLinkIcon, PlusIcon, TrashIcon } from "../../icons";
import { deferDestructive, toastError } from "../toast/toastBus";
import WhenPicker from "../../common/WhenPicker";
import "../../common/stickyNote.css";
// The scroll area and the page heading are those of Settings.
import "../settings-screen/SettingsScreen.css";
import "./RemindersScreen.css";

/** Add a reminder, or change the note and time of one. */
const ReminderForm: React.FC<{ reminder?: Reminder; onClose: () => void }> = ({ reminder, onClose }) => {
  const [url, setUrl] = useState("");
  const [note, setNote] = useState(reminder?.note ?? "");
  const [at, setAt] = useState<number | null>(
    () => reminder?.dueAt ?? timeChoices().find((c) => c.key === "tomorrow")!.at,
  );
  const [error, setError] = useState<string | null>(null);

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      if (reminder) await invoke("reminder_update", { id: reminder.id, note, dueAt: at });
      else await invoke("reminder_create", { url, note, dueAt: at });
      onClose();
    } catch (err) {
      setError(userError(err, "The reminder was not saved. Try again."));
    }
  };

  return (
    <form className="rem-form" onSubmit={save}>
      {!reminder && (
        <TextField
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder="Paste a link"
          aria-label="Link"
          spellCheck={false}
          autoFocus
        />
      )}
      <textarea
        className="sticky"
        value={note}
        maxLength={MAX_NOTE}
        placeholder="Add a note"
        aria-label="Note"
        onChange={(e) => setNote(e.target.value)}
        autoFocus={!!reminder}
      />
      <WhenPicker value={at} onChange={setAt} />
      {error && <p className="rem-error" role="alert">{error}</p>}
      <div className="rem-actions rem-actions--end">
        <Button onClick={onClose}>Cancel</Button>
        <Button type="submit" kind="primary" disabled={at === null || (!reminder && !url.trim())}>
          {reminder ? "Save" : "Set reminder"}
        </Button>
      </div>
    </form>
  );
};

const ReminderRow: React.FC<{ reminder: Reminder }> = ({ reminder: r }) => {
  const [editing, setEditing] = useState(false);
  const done = r.doneAt !== null;
  const run = (command: string, failed: string) =>
    invoke(command, { id: r.id }).catch((e) => toastError(failed, e));

  return (
    <div className="rem-row">
      <div className="rem-head">
        <IconTile on={isDue(r)}>
          {done ? <CheckIcon size="large" /> : <AlarmIcon size="large" />}
        </IconTile>
        <RowInfo label={r.site} desc={<span className="rem-link" title={r.url}>{shortLink(r.url)}</span>} />
        <span className="rem-when">{done ? `Done ${formatWhen(r.doneAt!)}` : formatWhen(r.dueAt)}</span>
      </div>
      {editing ? (
        <ReminderForm reminder={r} onClose={() => setEditing(false)} />
      ) : (
        <>
          {r.note && <p className="sticky">{r.note}</p>}
          <div className="rem-actions">
            <Button
              size="regular"
              kind={isDue(r) ? "primary" : "fill"}
              onClick={() => run("reminder_open", "Could not open the link")}
            >
              <OpenLinkIcon />
              Open link
            </Button>
            {!done && (
              <Button size="regular" onClick={() => run("reminder_finish", "Could not finish the reminder")}>
                <CheckIcon />
                Done
              </Button>
            )}
            <Button size="regular" onClick={() => setEditing(true)}>
              <EditIcon />
              {done ? "Remind me again" : "Edit"}
            </Button>
            <IconButton
              label="Delete"
              kind="danger"
              size="regular"
              className="rem-delete"
              onClick={() =>
                deferDestructive("Reminder deleted", () => invoke("reminder_delete", { id: r.id }), {
                  key: `reminder-delete:${r.id}`,
                  hides: [`reminder:${r.id}`],
                  errorPrefix: "Could not delete the reminder",
                })
              }
            >
              <TrashIcon />
            </IconButton>
          </div>
        </>
      )}
    </div>
  );
};

const RemindersScreen: React.FC<{ reminders: Reminder[] }> = ({ reminders }) => {
  const [adding, setAdding] = useState(false);
  const gone = usePendingRemovals();
  const here = reminders.filter((r) => !gone.has(`reminder:${r.id}`));
  const sections = [
    { title: "Due", items: here.filter(isDue) },
    { title: "Upcoming", items: here.filter((r) => r.firedAt === null && r.doneAt === null) },
    {
      title: "Done",
      items: here.filter((r) => r.doneAt !== null).sort((a, b) => b.doneAt! - a.doneAt!),
    },
  ].filter((s) => s.items.length > 0);

  return (
    <div className="settings-screen">
      <div className="rem-page">
        <header className="rem-head">
          <div className="rem-title">
            <h2 className="set-section-name">Reminders</h2>
            <p className="ui-row-desc">Links to open again at a time you choose. They stay on this device.</p>
          </div>
          {!adding && (
            <Button kind="primary" onClick={() => setAdding(true)}>
              <PlusIcon />
              Add reminder
            </Button>
          )}
        </header>

        {adding && (
          <Block title="New reminder">
            <ReminderForm onClose={() => setAdding(false)} />
          </Block>
        )}

        {sections.length === 0 && !adding && (
          <div className="rem-empty">
            <p className="ui-row-label">No reminders yet</p>
            <p className="ui-row-desc">
              {isLinux
                ? "Click Add reminder and paste a link you want to come back to."
                : "Copy a link in any app, for example to a video or a post. A popup asks when to remind you."}
            </p>
          </div>
        )}

        {sections.map((s) => (
          <Block key={s.title} title={s.title} count={s.items.length}>
            {s.items.map((r) => (
              <ReminderRow key={r.id} reminder={r} />
            ))}
          </Block>
        ))}
      </div>
    </div>
  );
};

export default RemindersScreen;
