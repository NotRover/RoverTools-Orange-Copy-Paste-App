import React from "react";
import { UserAvatar } from "../../../UserAvatar";
import { CardChip } from "../../../entry-types/EntryTypePill";
import type { EntryOwner } from "../../../../hooks/useEntryOwners";
import { personHue } from "../../../../looks";
import "../../groups-screen/memberFaces.css";
import "./OwnerChip.css";

/**
 * Who an item in a group came from, with their picture in their own color.
 *
 * On the clipboard and notes screens only an item from someone else has it:
 * everything there is yours by default. In a group every item has it, and `mine`
 * says "You".
 */
const OwnerChip: React.FC<{
  /** Null for a member who has left. */
  owner: EntryOwner | null;
  mine?: boolean;
  /** See `CardChip`. */
  opens?: boolean;
}> = ({ owner, mine, opens }) => {
  const known = owner?.display_name?.trim() ?? "";
  const name = mine ? "You" : known || "A member";
  return (
    <CardChip
      className={`card-owner-chip${mine ? " card-owner-chip--mine" : ""}`}
      opens={opens}
      tooltip={mine ? "You shared this" : `Shared by ${name}`}
    >
      <span
        className="mf-face"
        style={{ "--group-hue": personHue(owner?.user_id ?? "") } as React.CSSProperties}
      >
        <UserAvatar className="mf-pic" url={owner?.avatar_url} label={known} glyphSize="small" />
      </span>
      <span className="card-owner-name">{name}</span>
    </CardChip>
  );
};

export default OwnerChip;
