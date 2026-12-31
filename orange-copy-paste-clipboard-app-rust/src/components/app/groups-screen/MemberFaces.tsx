import React from "react";
import type { GroupMember } from "../../../types";
import { UserAvatar } from "../../UserAvatar";
import { personHue } from "../../../looks";
import "./memberFaces.css";

/** Most faces a pile shows; the rest become "+N". */
const MAX_FACES = 3;

/**
 * The other people in a group as a small stack of faces, online first, each
 * with a green dot while they are online. You are left out: your own
 * presence is true everywhere and says nothing. The tooltip names everyone.
 */
export const MemberFaces: React.FC<{
  members: GroupMember[];
  selfUserId: string | null | undefined;
  /** Everyone in the group, counting members the list may not carry. */
  memberCount: number;
}> = ({ members, selfUserId, memberCount }) => {
  const others = members
    .filter((m) => m.user_id !== selfUserId)
    .sort((a, b) => Number(b.online) - Number(a.online));
  if (others.length === 0) return null;

  const shown = others.slice(0, MAX_FACES);
  // Members the list does not carry still count toward "+N".
  const hidden = Math.max(others.length, memberCount - 1) - shown.length;
  const online = others.filter((m) => m.online).length;
  const names = others
    .map((m) => `${m.display_name || "Member"}${m.online ? " (online)" : ""}`)
    .join(", ");

  return (
    <span
      className="mf-pile"
      role="img"
      aria-label={`${online} of ${others.length} others online`}
      data-tooltip={names}
      data-tooltip-pos="below"
    >
      {shown.map((m) => (
        <span
          key={m.user_id}
          className="mf-face"
          style={{ "--group-hue": personHue(m.user_id) } as React.CSSProperties}
        >
          <UserAvatar
            className="mf-pic"
            url={m.avatar_url}
            label={m.display_name || ""}
            glyphSize="small"
          />
          {m.online && <span className="mf-online" />}
        </span>
      ))}
      {hidden > 0 && <span className="mf-more">+{hidden}</span>}
    </span>
  );
};

export default MemberFaces;
