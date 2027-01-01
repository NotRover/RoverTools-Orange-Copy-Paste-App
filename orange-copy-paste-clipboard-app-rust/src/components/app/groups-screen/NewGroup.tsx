import React, { useEffect, useRef, useState } from "react";
import { groupLook } from "../../../looks";
import { Button } from "../../../design/Button";
import { TextField } from "../../../design/Fields";
import GroupAvatar, { ColorSwatches, IconChoice } from "./GroupAvatar";
import "./NewGroup.css";

export interface NewGroupChoice {
  name: string;
  icon: string;
  color: string;
}

/** Making a group, under its row in the list. The list does not scroll meanwhile:
 *  the form always fits, and only its icons do (NewGroup.css). */
export const NewGroup: React.FC<{
  signedIn: boolean;
  loading: boolean;
  onCreate: (group: NewGroupChoice) => void;
  onClose: () => void;
}> = ({ signedIn, loading, onCreate, onClose }) => {
  const [name, setName] = useState("");
  // Starts as a pick of its own, so the group gets what is shown.
  const [look, setLook] = useState(() => {
    const { icon, color } = groupLook(crypto.randomUUID());
    return { icon: icon.key, color: color.key };
  });
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  const ready = signedIn && !!name.trim() && !loading;
  return (
    <form
      className="gl-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready) onCreate({ name: name.trim(), ...look });
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
      }}
    >
      <div className="ng-name">
        <GroupAvatar id="" {...look} />
        <TextField
          ref={input}
          placeholder="Group name"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </div>
      <ColorSwatches color={look.color} onPick={(color) => setLook((l) => ({ ...l, color }))} />
      <IconChoice
        icon={look.icon}
        hue={groupLook("", look.icon, look.color).color.fill}
        onPick={(icon) => setLook((l) => ({ ...l, icon }))}
      />
      {!signedIn && <p className="gl-meta">Sign in on the Account screen first.</p>}
      <Button type="submit" kind="primary" disabled={!ready}>
        {loading ? "Creating..." : "Create"}
      </Button>
    </form>
  );
};
