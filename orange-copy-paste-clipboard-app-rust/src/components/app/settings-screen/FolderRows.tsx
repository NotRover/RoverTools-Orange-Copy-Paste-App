import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { formatBytes } from "../../../types";
import { useKept } from "../../../kept";
import { Button, JoinedButtons } from "../../../design/Button";
import { RowInfo } from "../../../design/Rows";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import { FolderOpenIcon } from "../../icons";
import "./folderRows.css";

/* Where the data and the log are, and moving them. Rust shows the folder picker,
 * checks the folder and does the move (`folders.rs`). Moving the data ends in a
 * restart, so this asks first. */

interface Folders {
  data: string;
  logs: string;
  dataStandard: boolean;
  logsStandard: boolean;
}

interface Choice {
  path: string;
  /** It holds data from this app, which would be used instead of copying. */
  hasData: boolean;
  bytes: number;
}

type Folder = "data" | "logs";

const errText = (e: unknown) =>
  typeof e === "string" ? e : "The folder could not be changed. Try again.";

const readFolders = (set: (folders: Folders) => void) =>
  invoke<Folders>("folders_get").then(set).catch(console.error);

export const FolderRows: React.FC<{
  /** Whether a folder is not the standard one, for the section's changed mark. */
  onChanged: (changed: boolean) => void;
}> = ({ onChanged }) => {
  const [folders, setFolders] = useKept<Folders | null>("local:folders", null);
  const [choice, setChoice] = useState<Choice | null>(null);
  const [copied, setCopied] = useState<{ done: number; total: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<{ folder: Folder; text: string } | null>(null);

  useEffect(() => {
    void readFolders(setFolders);
  }, [setFolders]);

  const changed = folders !== null && !(folders.dataStandard && folders.logsStandard);
  useEffect(() => onChanged(changed), [changed, onChanged]);

  const run = async (folder: Folder, work: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError({ folder, text: errText(e) });
    } finally {
      setBusy(false);
    }
  };

  const change = (folder: Folder, standard: boolean) =>
    run(folder, async () => {
      if (folder === "data") {
        setChoice(await invoke<Choice | null>("folders_choose_data", { standard }));
      } else if (await invoke<boolean>("folders_set_logs", { standard })) {
        await readFolders(setFolders);
      }
    });

  const move = ({ path, hasData, bytes }: Choice) =>
    run("data", async () => {
      setChoice(null);
      if (!hasData) setCopied({ done: 0, total: bytes });
      const stop = await listen<{ done: number; total: number }>("folders:copied", (e) => setCopied(e.payload));
      try {
        // The app restarts when this works.
        await invoke("folders_move_data", { path, take: hasData });
      } finally {
        stop();
        setCopied(null);
      }
    });

  const row = (folder: Folder, label: string, desc: string, open: string) => {
    const standard = !folders || (folder === "data" ? folders.dataStandard : folders.logsStandard);
    return (
      <div className="ui-row ui-row--stack">
        <div className="ui-row-header folder-head">
          <RowInfo
            label={label}
            desc={
              <>
                {desc}
                {folders && <span className="folder-path">{folders[folder]}</span>}
              </>
            }
            changed={!standard}
          />
          <JoinedButtons label={label}>
            {!standard && (
              <Button
                onClick={() => void change(folder, true)}
                disabled={busy}
                data-tooltip="Back to the standard folder"
              >
                Reset
              </Button>
            )}
            <Button onClick={() => void change(folder, false)} disabled={busy}>
              Change
            </Button>
            <Button onClick={() => void invoke(open)}>
              <FolderOpenIcon />
              Open
            </Button>
          </JoinedButtons>
        </div>
        {folder === "data" && copied && (
          <div className="folder-copy" role="status">
            <div className="folder-bar">
              <span style={{ width: `${copied.total ? Math.min(100, (copied.done / copied.total) * 100) : 0}%` }} />
            </div>
            <span className="ui-row-desc">
              {`Copied ${formatBytes(copied.done)} of ${formatBytes(copied.total)}. The app restarts when it is done.`}
            </span>
            <Button size="regular" onClick={() => void invoke("folders_stop_move")}>
              Cancel
            </Button>
          </div>
        )}
        {error?.folder === folder && (
          <p className="ui-row-desc ui-row-desc--warn folder-error" role="alert">
            {error.text}
          </p>
        )}
      </div>
    );
  };

  return (
    <>
      {row("data", "Data folder", "Your history, notes and settings.", "open_data_folder")}
      {row("logs", "Log folder", "Attach app.log to a bug report.", "open_log_folder")}
      <ConfirmDeleteDialog
        open={choice !== null}
        title={choice?.hasData ? "Use the data in this folder?" : "Move your data to this folder?"}
        message={
          choice && (
            <>
              <span className="folder-target">{choice.path}</span>
              {choice.hasData
                ? "It already has history and notes from this app. The app restarts and opens them. The data you use now stays in its folder."
                : `The app copies ${formatBytes(choice.bytes)}, restarts, and then deletes the old copy.`}
            </>
          )
        }
        confirmLabel={choice?.hasData ? "Use and restart" : "Move and restart"}
        confirmKind="primary"
        noOptOut
        onCancel={() => setChoice(null)}
        onConfirm={() => choice && void move(choice)}
      />
    </>
  );
};
