import React, { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MaximizeIcon, MinimizeIcon, RestoreIcon, WindowCloseIcon } from "../../icons";
import "./TitleBar.css";

const WindowControls: React.FC = () => {
  const win = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    win.isMaximized().then(setMaximized);
    const unlisten = win.onResized(() => win.isMaximized().then(setMaximized));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  return (
    <div className="win-controls">
      <button
        className="win-btn"
        onClick={() => win.minimize()}
        aria-label="Minimize"
        data-tooltip="Minimize"
        data-tooltip-pos="below"
      >
        <MinimizeIcon />
      </button>
      <button
        className="win-btn"
        onClick={() => (maximized ? win.unmaximize() : win.maximize())}
        aria-label={maximized ? "Restore" : "Maximize"}
        data-tooltip={maximized ? "Restore" : "Maximize"}
        data-tooltip-pos="below"
      >
        {maximized ? <RestoreIcon /> : <MaximizeIcon />}
      </button>
      <button
        className="win-btn win-btn--close"
        onClick={() => win.close()}
        aria-label="Close"
        data-tooltip="Close"
        data-tooltip-pos="below"
      >
        <WindowCloseIcon />
      </button>
    </div>
  );
};

/** The top of the window: the app's name, the open screen's, and the window buttons.
 *  Anywhere else on it moves the window. */
const TitleBar: React.FC<{ heading: string }> = ({ heading }) => (
  <header className="titlebar" data-tauri-drag-region>
    <span className="titlebar-name">Orange Copy Paste</span>
    <span className="titlebar-heading">{heading}</span>
    <WindowControls />
  </header>
);

export default TitleBar;
