import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  IconAlarm,
  IconCheck,
  IconExternalLink,
  IconPencil,
  IconPlus,
  IconTrash,
} from "@tabler/icons-react";
import type { Reminder } from "../../../types";
import { formatWhen, isDue, MAX_NOTE, shortLink, timeChoices } from "../../../reminders";
import { isLinux } from "../../../platform";
import { userError } from "../../../userError";
import { usePendingRemovals } from "../../../hooks/pendingRemoval";
import { deferDestructive, toastError } from "../toast/toastBus";
import WhenPicker from "../../common/WhenPicker";
import "../../common/stickyNote.css";
// Reuses the shared scr-* page header and set-section-* heading styles.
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
        <input
          className="rem-input"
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
      <div className="rem-form-actions">
        <button type="button" className="settings-action-btn" onClick={onClose}>
          Cancel
        </button>
        <button
          type="submit"
          className="settings-action-btn rem-primary"
          disabled={at === null || (!reminder && !url.trim())}
        >
          {reminder ? "Save" : "Set reminder"}
        </button>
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
    <li className={`rem-row${done ? " rem-row--done" : ""}`}>
      <div className="rem-row-head">
        <span className="rem-site">{r.site}</span>
        <span className="rem-when">
          {done ? `Done ${formatWhen(r.doneAt!)}` : formatWhen(r.dueAt)}
        </span>
      </div>
      <p className="rem-link" title={r.url}>
        {shortLink(r.url)}
      </p>
      {editing ? (
        <ReminderForm reminder={r} onClose={() => setEditing(false)} />
      ) : (
        <>
          {r.note && <p className="sticky">{r.note}</p>}
          <div className="rem-actions">
            <button
              type="button"
              className="settings-action-btn"
              onClick={() => run("reminder_open", "Could not open the link")}
            >
              <IconExternalLink size={14} /> Open link
            </button>
            {!done && (
              <button
                type="button"
                className="settings-action-btn"
                onClick={() => run("reminder_finish", "Could not finish the reminder")}
              >
                <IconCheck size={14} /> Done
              </button>
            )}
            <button type="button" className="settings-action-btn" onClick={() => setEditing(true)}>
              <IconPencil size={14} /> {done ? "Remind me again" : "Edit"}
            </button>
            <button
              type="button"
              className="settings-action-btn"
              onClick={() =>
                deferDestructive("Reminder deleted", () => invoke("reminder_delete", { id: r.id }), {
                  key: `reminder-delete:${r.id}`,
                  hides: [`reminder:${r.id}`],
                  errorPrefix: "Could not delete the reminder",
                })
              }
            >
              <IconTrash size={14} /> Delete
            </button>
          </div>
        </>
      )}
    </li>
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
    <div className="reminders-screen">
      <div className="reminders-inner">
        <header className="scr-head rem-head">
          <div>
            <span className="scr-eyebrow">Come back later</span>
            <h2 className="scr-title">Reminders</h2>
            <p className="scr-subtitle">
              Links to open again at a time you choose. They stay on this computer.
            </p>
          </div>
          {!adding && (
            <button type="button" className="settings-action-btn" onClick={() => setAdding(true)}>
              <IconPlus size={14} /> Add reminder
            </button>
          )}
        </header>

        {adding && <ReminderForm onClose={() => setAdding(false)} />}

        {sections.length === 0 && !adding && (
          <div className="rem-empty">
            <IconAlarm size={40} stroke={1.3} />
            <p className="rem-empty-title">No reminders yet</p>
            <p>
              {isLinux
                ? "Click Add reminder and paste a link you want to come back to."
                : "Copy a link to a post or a video, for example on Instagram, Facebook or TikTok. A popup asks when to remind you. For any other link, click Add reminder."}
            </p>
          </div>
        )}

        {sections.map((s) => (
          <section key={s.title} className="rem-section">
            <h3 className="set-section-title">{s.title}</h3>
            <ul className="rem-list">
              {s.items.map((r) => (
                <ReminderRow key={r.id} reminder={r} />
              ))}
            </ul>
          </section>
        ))}
      </div>
    </div>
  );
};

export default RemindersScreen;
