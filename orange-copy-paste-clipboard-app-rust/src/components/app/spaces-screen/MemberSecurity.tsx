import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { MemberSecurityState, PersonSecurity } from "../../../types";
import { userError } from "../../../userError";

interface MemberSecurityProps {
  userId: string;
  name: string;
  /** Reloads the code when the member's state changes while this is open. */
  state: MemberSecurityState;
}

/**
 * The code two people compare to be sure the server did not put somebody else
 * between them, opened under a member's row.
 */
const MemberSecurity: React.FC<MemberSecurityProps> = ({ userId, name, state }) => {
  const [person, setPerson] = useState<PersonSecurity | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let live = true;
    invoke<PersonSecurity>("person_security", { userId })
      .then((p) => live && setPerson(p))
      .catch((e) => live && setError(userError(e, "The code could not be loaded. Try again.")));
    return () => {
      live = false;
    };
  }, [userId, state]);

  const confirm = async (code: string) => {
    setSaving(true);
    setError(null);
    try {
      // Rust refuses a code that changed while this was open.
      setPerson(await invoke<PersonSecurity>("person_security_confirm", { userId, code }));
    } catch (e) {
      setError(userError(e, "That was not saved. Try again."));
    } finally {
      setSaving(false);
    }
  };

  const text = () => {
    switch (person?.state) {
      case "changed":
        return `${name}'s security code changed. This happens when they reset their account. It can also mean that someone is posing as them. New keys do not go to them until you confirm. Call them and compare this new code.`;
      case "disputed":
        return `Your devices have different codes for ${name}. Call them and compare this one.`;
      case "verified":
        return `You compared this code with ${name}${person.checked_at ? ` on ${new Date(person.checked_at).toLocaleDateString()}` : ""}.`;
      case "none":
        return `${name} has no security code yet. It appears once they update the app.`;
      default:
        return `Compare this code with ${name}, in person or on a call. They find it under your name in this list. If both are the same, nobody is between you.`;
    }
  };

  return (
    <div className="sp-security">
      {person && <p className="sp-security-text">{text()}</p>}
      {person?.code && <code className="sp-security-code">{person.code}</code>}
      {person?.code && person.state !== "verified" && (
        <button
          type="button"
          className="sp-btn"
          disabled={saving}
          onClick={() => void confirm(person.code as string)}
        >
          The codes match
        </button>
      )}
      {error && (
        <p className="sp-security-text" role="alert">
          {error}
        </p>
      )}
    </div>
  );
};

export default MemberSecurity;
