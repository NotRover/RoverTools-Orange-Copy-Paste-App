import React, { useState } from "react";
import AccountStatus from "./AccountStatus";
import GroupStack from "./GroupStack";
import type { AppScreen, AppTheme, SyncIndicator } from "../../../types";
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
  // The theme icon spins in when it is clicked, not when the app opens.
  const [themeClicked, setThemeClicked] = useState(false);

  // The dot on the Groups icon carries the sync status. Signed out is a muted
  // grey rather than no dot: no dot would read as "no status", and this is one.
  const syncColor =
    syncState === "connected" ? "var(--green)" :
    syncState === "syncing"   ? "var(--blue)" :
    syncState === "offline"   ? "var(--amber)" :
                                "var(--gray)";

  // The dot is a color only, so its meaning is said to a screen reader.
  const groupsLabel =
    syncState === "connected" ? "Groups, synced" :
    syncState === "syncing"   ? "Groups, syncing" :
    syncState === "offline"   ? "Groups, cannot reach the server" :
                                "Groups, not signed in";

  return (
  <aside className="sidebar">
    {/* Logo */}
    <div className="sidebar-logo" data-tauri-drag-region>
      <img
        src={
          theme === "dark"
            ? "/Smart Clipboard Logo Dark.svg"
            : "/Smart Clipboard Logo.svg"
        }
        width="40"
        height="40"
        alt="Orange Copy Paste"
      />
    </div>

    <div className="sidebar-divider" />

    {/* Top nav */}
    <nav className="sidebar-nav">
      <button
        className={`nav-btn nav-btn--clipboard ${screen === "clipboard" ? "active" : ""}`}
        onClick={() => onNavigate("clipboard")}
        aria-label="Clipboard"
        aria-current={screen === "clipboard" ? "page" : undefined}
        data-tooltip="Clipboard"
        data-tooltip-pos="right"
      >
        <NavIcon name="clipboard" />
      </button>
      <button
        className={`nav-btn nav-btn--notes ${screen === "notes" ? "active" : ""}`}
        onClick={() => onNavigate("notes")}
        aria-label="Notes"
        aria-current={screen === "notes" ? "page" : undefined}
        data-tooltip="Notes"
        data-tooltip-pos="right"
      >
        <NavIcon name="notes" />
      </button>
      <button
        className={`nav-btn nav-btn--reminders ${screen === "reminders" ? "active" : ""}`}
        onClick={() => onNavigate("reminders")}
        aria-label={dueReminders > 0 ? `Reminders, ${dueReminders} due` : "Reminders"}
        aria-current={screen === "reminders" ? "page" : undefined}
        data-tooltip="Reminders"
        data-tooltip-pos="right"
      >
        <NavIcon name="reminders" />
        {dueReminders > 0 && (
          <span className="nav-badge">{dueReminders > 9 ? "9+" : dueReminders}</span>
        )}
      </button>
      <button
        className={`nav-btn nav-btn--groups ${groupsActive ? "active" : ""} ${syncState === "syncing" ? "nav-btn--syncing" : ""}`}
        onClick={() => onNavigate("groups")}
        aria-label={groupsLabel}
        aria-current={groupsActive ? "page" : undefined}
        data-tooltip="Groups"
        data-tooltip-pos="right"
      >
        <GroupStack signedIn={signedIn} dotColor={syncColor} />
      </button>
    </nav>

    {/* Bottom actions */}
    <div className="sidebar-bottom">
      <button
        className="nav-btn"
        onClick={() => {
          setThemeClicked(true);
          onToggleTheme();
        }}
        aria-label={theme === "dark" ? "Light mode" : "Dark mode"}
        data-tooltip={theme === "dark" ? "Light mode" : "Dark mode"}
        data-tooltip-pos="right"
      >
        {/* Keyed so the spin plays on every change. */}
        <NavIcon key={theme} name={theme === "dark" ? "light" : "dark"} turn={themeClicked} />
      </button>

      <button
        className={`nav-btn ${screen === "guide" ? "active" : ""}`}
        onClick={() => onNavigate("guide")}
        aria-label="Guide"
        aria-current={screen === "guide" ? "page" : undefined}
        data-tooltip="Guide"
        data-tooltip-pos="right"
      >
        <NavIcon name="guide" />
      </button>

      {/* The badge lives here rather than on the account button: invites are
          one of several things the centre reports, and a count on Account
          pointed at a screen that no longer answers it. */}
      <button
        className={`nav-btn ${notificationsOpen ? "active" : ""}`}
        onClick={(e) =>
          onToggleNotifications(e.currentTarget.getBoundingClientRect())
        }
        aria-label={
          unreadNotifications > 0 ? `Notifications, ${unreadNotifications} unread` : "Notifications"
        }
        data-tooltip="Notifications"
        data-tooltip-pos="right"
        data-notif-bell=""
        aria-expanded={notificationsOpen}
      >
        <NavIcon name="bell" />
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
        aria-label="Settings"
        aria-current={screen === "settings" ? "page" : undefined}
        data-tooltip="Settings"
        data-tooltip-pos="right"
      >
        <NavIcon name="settings" />
      </button>
    </div>
  </aside>
  );
};

export default Sidebar;
