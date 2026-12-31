import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { SyncInvite } from "../../../types";
import { Button, IconButton } from "../../../design/Button";
import { TextField } from "../../../design/Fields";
import { RowInfo } from "../../../design/Rows";
import { CheckIcon, CloseIcon, CopyIcon, LinkIcon } from "../../icons";
import { inviteExpiry } from "./inviteExpiry";
import "./InviteRows.css";

/** Show an invite code as XXXX-XXXX when it is a plain 8-char code. */
function formatInviteCode(code: string): string {
  const c = code.replace(/[^a-zA-Z0-9]/g, "").toUpperCase();
  return c.length === 8 ? `${c.slice(0, 4)}-${c.slice(4)}` : code;
}

/** The ways to get people into a group: its code, a link, an email, and the invites
 *  still open. In the group's column, and in the list right after creating it. */
export const InviteRows: React.FC<{
  code: string | null | undefined;
  /** Invites from this account to this group that nobody answered yet. */
  sent: SyncInvite[];
  onInvite: (email: string) => Promise<void>;
  onRevoke: (inviteId: string) => void;
}> = ({ code, sent, onInvite, onRevoke }) => {
  const [email, setEmail] = useState("");
  const [inviting, setInviting] = useState(false);
  const [copied, setCopied] = useState<string | null>(null);
  const copyTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(copyTimer.current), []);

  const copy = (key: string, text: string) => {
    navigator.clipboard.writeText(text).catch(() => {});
    clearTimeout(copyTimer.current);
    setCopied(key);
    copyTimer.current = setTimeout(() => setCopied(null), 1600);
  };

  // The https form, built in Rust from the configured server URL: mail and chat
  // clients strip an orange:// link, and the page it lands on offers the app plus
  // a download when it is not installed. Falls back to the deep link if the
  // command fails, which is what shipped before.
  const copyInviteLink = async (code: string) => {
    let link = `orange://join?code=${code}`;
    try {
      // Dashed, so the URL reads the way the code is shown everywhere else; the
      // backend normalizes it either way.
      link = await invoke<string>("group_invite_link", {
        inviteCode: formatInviteCode(code),
      });
    } catch {
      // keep the deep link
    }
    copy("link", link);
  };

  const sendInvite = async () => {
    if (!email.trim()) return;
    setInviting(true);
    try {
      await onInvite(email.trim());
      setEmail("");
    } finally {
      setInviting(false);
    }
  };

  return (
    <>
      {code && (
        <div className="ui-row">
          <RowInfo
            label={
              <code className="invite-code">{formatInviteCode(code)}</code>
            }
            desc="Lets people ask to join"
          />
          <span className="invite-buttons">
            <IconButton
              size="large"
              label={copied === "code" ? "Copied" : "Copy code"}
              data-tooltip-pos="left"
              onClick={() => copy("code", formatInviteCode(code))}
            >
              {copied === "code" ? <CheckIcon size="large" /> : <CopyIcon size="large" />}
            </IconButton>
            <IconButton
              size="large"
              label={copied === "link" ? "Copied" : "Copy invite link"}
              data-tooltip-pos="left"
              onClick={() => void copyInviteLink(code)}
            >
              {copied === "link" ? <CheckIcon size="large" /> : <LinkIcon size="large" />}
            </IconButton>
          </span>
        </div>
      )}
      <div className="ui-row invite-email">
        <TextField
          type="email"
          placeholder="Invite by email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void sendInvite();
          }}
        />
        <Button onClick={() => void sendInvite()} disabled={inviting || !email.trim()}>
          {inviting ? "..." : "Send"}
        </Button>
      </div>
      {sent.map((i) => (
        <div key={i.id} className="ui-row">
          <RowInfo label={i.invitee_email} desc={`Invited. ${inviteExpiry(i.expires_at)}.`} />
          <IconButton
            size="regular"
            label="Withdraw invite"
            data-tooltip-pos="left"
            onClick={() => onRevoke(i.id)}
          >
            <CloseIcon size="large" />
          </IconButton>
        </div>
      ))}
    </>
  );
};
