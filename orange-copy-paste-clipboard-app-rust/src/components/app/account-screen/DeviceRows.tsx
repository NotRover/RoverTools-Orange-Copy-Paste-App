import React from "react";
import type { SyncDevice } from "../../../types";
import { Button } from "../../../design/Button";
import { RowInfo } from "../../../design/Rows";
import {
  AndroidIcon,
  AppleIcon,
  ChevronDownIcon,
  DesktopIcon,
  LinuxIcon,
  WindowsIcon,
} from "../../icons";

/** The system's logo and name, from the reported platform string (Rust's
 *  `std::env::consts::OS`: "windows", "macos", "ios", "android", "linux").
 *  Anything unrecognised shows a plain monitor. */
function system(platform: string) {
  const p = platform.toLowerCase();
  if (p.includes("windows") || p.includes("win32")) return { Icon: WindowsIcon, name: "Windows" };
  if (p.includes("ios")) return { Icon: AppleIcon, name: "iOS" };
  if (p.includes("mac") || p.includes("darwin")) return { Icon: AppleIcon, name: "macOS" };
  if (p.includes("android")) return { Icon: AndroidIcon, name: "Android" };
  if (p.includes("linux")) return { Icon: LinuxIcon, name: "Linux" };
  return { Icon: DesktopIcon, name: platform };
}

/** One row per signed-in device. A click opens its version and removal. */
export const DeviceRows: React.FC<{
  devices: SyncDevice[];
  isOnline: (d: SyncDevice) => boolean;
  /** "5m ago", or null when the time is not known. */
  ago: (ts: number | null) => string | null;
  onRemove: (id: string) => void;
}> = ({ devices, isOnline, ago, onRemove }) => (
  <>
    {devices.map((d) => {
      const online = isOnline(d);
      const seen = ago(d.last_seen_at);
      const { Icon, name } = system(d.platform);
      const facts = [
        d.is_current
          ? "This device"
          : d.same_machine
            ? "This computer, older sign-in"
            : name,
        online ? "online" : seen ? `last seen ${seen}` : "offline",
      ];
      return (
        <details key={d.id} name="device" className="acct-device">
          <summary className="ui-press">
            <span className="acct-lead">
              <span className={`acct-tile${online ? " acct-tile--online" : ""}`}>
                <Icon size="xlarge" />
              </span>
              <RowInfo
                label={d.device_name || "Unknown device"}
                desc={facts.filter(Boolean).join(" - ")}
              />
            </span>
            <ChevronDownIcon size="large" className="acct-device-chevron" />
          </summary>
          <div className="acct-device-body">
            <div className="acct-device-line">
              App version
              <span className="acct-value">{d.app_version || "Unknown"}</span>
            </div>
            {!d.is_current && (
              <div className="acct-device-line">
                Removing this device signs it out
                <Button kind="danger" size="regular" onClick={() => onRemove(d.id)}>
                  Remove
                </Button>
              </div>
            )}
          </div>
        </details>
      );
    })}
  </>
);
