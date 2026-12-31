import React from "react";
import { IconAlarm } from "@tabler/icons-react";
import AccountStatus from "./AccountStatus";
import GroupStack from "./GroupStack";
import type { AppScreen, AppTheme, SyncIndicator } from "../../../types";
import { ClipboardIcon, NotesIcon, KeyboardIcon } from "../../icons";
import NavIcon from "./NavIcon";
import "./Sidebar.css";

interface SidebarProps {
  screen: AppScreen;
  theme: AppTheme;
  syncState: SyncIndicator;
  signedIn: boolean;
  /** Reminders that came due and have not been answered. */
  dueReminders?: number;
  /** Unread rows in the notification centre. */
  unreadNotifications?: number;
  /** Whether the notification popout is open, for the pressed state. */
  notificationsOpen?: boolean;
  onNavigate: (screen: AppScreen) => void;
  onToggleTheme: () => void;
  /** Toggle the notification popout, anchored to the bell that was clicked. */
  onToggleNotifications: (anchor: DOMRect) => void;
}

const Sidebar: React.FC<SidebarProps> = ({
  screen,
  theme,
  syncState,
  signedIn,
  dueReminders = 0,
  unreadNotifications = 0,
  notificationsOpen = false,
  onNavigate,
  onToggleTheme,
  onToggleNotifications,
}) => {
  const groupsActive = screen === "groups";

  // The dot on the Groups icon carries the sync status. Signed out is a muted
  // grey rather than no dot: no dot would read as "no status", and this is one.
  const syncColor =
    syncState === "connected" ? "#22c55e" :
    syncState === "syncing"   ? "#3b82f6" :
    syncState === "offline"   ? "#f59e0b" :
                                "#6b7280";

  const syncTooltip =
    syncState === "connected" ? "Groups - Synced" :
    syncState === "syncing"   ? "Groups - Syncing..." :
    syncState === "offline"   ? "Groups - Signed in, cannot reach the server" :
                                "Groups - Not signed in";

  return (
  <aside className="sidebar">
    {/* Logo */}
    <div className="sidebar-logo">
      <img
        src={
          theme === "dark"
            ? "/Smart Clipboard Logo Dark.svg"
            : "/Smart Clipboard Logo.svg"
        }
        width="30"
        height="30"
        alt="Orange Copy Paste"
      />
    </div>

    <hr className="sidebar-divider" />

    {/* Top nav */}
    <nav className="sidebar-nav">
      <button
        className={`nav-btn ${screen === "clipboard" ? "active" : ""}`}
        onClick={() => onNavigate("clipboard")}
        data-tooltip="Clipboard"
        data-tooltip-pos="right"
      >
        <ClipboardIcon />
      </button>
      <button
        className={`nav-btn ${screen === "notes" ? "active" : ""}`}
        onClick={() => onNavigate("notes")}
        data-tooltip="Notes"
        data-tooltip-pos="right"
      >
        <NotesIcon />
      </button>
      <button
        className={`nav-btn ${screen === "reminders" ? "active" : ""}`}
        onClick={() => onNavigate("reminders")}
        data-tooltip="Reminders"
        data-tooltip-pos="right"
      >
        <IconAlarm size={20} />
        {dueReminders > 0 && (
          <span className="nav-badge">{dueReminders > 9 ? "9+" : dueReminders}</span>
        )}
      </button>
      <button
        className={`nav-btn nav-btn--groups ${groupsActive ? "active" : ""} ${syncState === "syncing" ? "nav-btn--syncing" : ""}`}
        onClick={() => onNavigate("groups")}
        data-tooltip={syncTooltip}
        data-tooltip-pos="right"
      >
        <GroupStack signedIn={signedIn} dotColor={syncColor} />
      </button>
      <button
        className={`nav-btn ${screen === "shortcuts" ? "active" : ""}`}
        onClick={() => onNavigate("shortcuts")}
        data-tooltip="Shortcuts"
        data-tooltip-pos="right"
      >
        <KeyboardIcon />
      </button>
    </nav>

    {/* Bottom actions */}
    <div className="sidebar-bottom">
      <button
        className="nav-btn"
        onClick={onToggleTheme}
        data-tooltip={theme === "dark" ? "Light mode" : "Dark mode"}
        data-tooltip-pos="right"
      >
        <NavIcon name={theme === "dark" ? "light" : "dark"} />
      </button>

      {/* The badge lives here rather than on the account button: invites are
          one of several things the centre reports, and a count on Account
          pointed at a screen that no longer answers it. */}
      <button
        className={`nav-btn ${notificationsOpen ? "active" : ""}`}
        onClick={(e) =>
          onToggleNotifications(e.currentTarget.getBoundingClientRect())
        }
        data-tooltip="Notifications"
        data-tooltip-pos="right"
        data-notif-bell=""
        aria-expanded={notificationsOpen}
      >
        <NavIcon name="bell" on={notificationsOpen} />
        {unreadNotifications > 0 && (
          <span className="nav-badge">
            {unreadNotifications > 9 ? "9+" : unreadNotifications}
          </span>
        )}
      </button>

      <AccountStatus
        signedIn={signedIn}
        syncState={syncState}
        active={screen === "account"}
        onOpenAccount={() => onNavigate("account")}
      />

      <button
        className={`nav-btn ${screen === "settings" ? "active" : ""}`}
        onClick={() => onNavigate("settings")}
        data-tooltip="Settings"
        data-tooltip-pos="right"
      >
        <NavIcon name="settings" on={screen === "settings"} />
      </button>
    </div>
  </aside>
  );
};

export default Sidebar;
