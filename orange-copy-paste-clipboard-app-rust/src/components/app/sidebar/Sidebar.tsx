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
        className={`nav-btn nav-btn--groups ${groupsActive ? "active" : ""} ${syncState === "syncing" ? "nav-btn--syncing" : ""}`}
        onClick={() => onNavigate("groups")}
        aria-label={syncTooltip}
        aria-current={groupsActive ? "page" : undefined}
        data-tooltip={syncTooltip}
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
        className={`nav-btn nav-btn--shortcuts ${screen === "shortcuts" ? "active" : ""}`}
        onClick={() => onNavigate("shortcuts")}
        aria-label="Shortcuts"
        aria-current={screen === "shortcuts" ? "page" : undefined}
        data-tooltip="Shortcuts"
        data-tooltip-pos="right"
      >
        <NavIcon name="shortcuts" />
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
