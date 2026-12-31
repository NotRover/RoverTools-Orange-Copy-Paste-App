import React, { useEffect, useState } from "react";
import type {
  Group,
  GroupMember,
  SendFilter,
  SyncInvite,
} from "../../../types";
import { usePendingRemovals } from "../../../hooks/pendingRemoval";
import { Button, IconButton } from "../../../design/Button";
import { SearchField } from "../../../design/Fields";
import { Block, OpenRow, RowInfo, ToggleRow } from "../../../design/Rows";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import { UserAvatar } from "../../UserAvatar";
import {
  BlockIcon,
  CloseIcon,
  CrownIcon,
  PaletteIcon,
  ShieldIcon,
} from "../../icons";
import { personHue } from "../../../looks";
import { MoreMenu } from "./ActionMenu";
import GroupAvatar, { GroupLookPicker } from "./GroupAvatar";
import MemberSecurity from "./MemberSecurity";
import { ShareRules } from "./ShareRules";
import { InviteRows } from "./InviteRows";
import "./GroupPanel.css";

/** The most people shown at first. A group with more gets a search and "N more". */
const PEOPLE_SHOWN = 6;

/** One person. What needs attention is said under the name; what can be done
 *  is in the menu. */
const Member: React.FC<{
  member: GroupMember;
  isSelf: boolean;
  /** Only for someone who may remove this person. */
  onRemove?: () => void;
}> = ({ member, isSelf, onRemove }) => {
  const [codeOpen, setCodeOpen] = useState(false);
  const { security } = member;
  // This member's code is not the one that was checked.
  const codeChanged = security === "changed" || security === "disputed";
  const toggleCode = () => setCodeOpen((o) => !o);
  const status = [
    member.role === "owner" && "Owner",
    security === "verified" && "Verified",
  ].filter(Boolean);
  return (
    <div>
      <div className="ui-row gp-member">
        <span
          className="gp-face"
          style={{ "--group-hue": personHue(member.user_id) } as React.CSSProperties}
        >
          <UserAvatar
            className="gp-pic"
            url={member.avatar_url}
            label={member.display_name || ""}
            glyphSize="large"
          />
          {member.online && <span className="gp-online" />}
        </span>
        <span className="gp-text">
          <span className="gp-label">{isSelf ? "You" : member.display_name || "Member"}</span>
          {codeChanged ? (
            <button type="button" className="gp-status gp-status--warn" onClick={toggleCode}>
              Security code changed
            </button>
          ) : !member.has_group_key ? (
            <span
              className="gp-status gp-status--warn"
              data-tooltip="They cannot read this group yet. The owner's app hands over the key and keeps retrying until it lands."
              data-tooltip-pos="below"
            >
              Waiting for the key
            </span>
          ) : (
            <span className="gp-status">
              {status.join(", ") || (member.online ? "Online" : "Offline")}
            </span>
          )}
        </span>
        {member.role === "owner" && (
          <span className="gp-crown" aria-hidden>
            <CrownIcon size="large" />
          </span>
        )}
        {(security || onRemove) && (
          <MoreMenu label={`Actions for ${member.display_name || "this member"}`}>
            {security && (
              <button type="button" className="card-menu-item" onClick={toggleCode}>
                <ShieldIcon />
                <span>{codeOpen ? "Hide security code" : "Security code"}</span>
              </button>
            )}
            {security && onRemove && <div className="card-menu-separator" />}
            {onRemove && (
              <button
                type="button"
                className="card-menu-item card-menu-item--danger"
                onClick={onRemove}
              >
                <BlockIcon />
                <span>Remove from group</span>
              </button>
            )}
          </MoreMenu>
        )}
      </div>
      {security && codeOpen && (
        <MemberSecurity
          userId={member.user_id}
          name={member.display_name || "this member"}
          state={security}
        />
      )}
    </div>
  );
};

/** The right column for one group. Keyed by the group, so another one starts
 *  with nothing typed and no picker open. */
export const GroupPanel: React.FC<{
  group: Group;
  selfUserId: string | null;
  autocopy: boolean;
  onAutocopy: (enabled: boolean) => void;
  showRemoved: boolean;
  onShowRemoved: (enabled: boolean) => void;
  onShareHistory: (enabled: boolean) => void;
  onMembersCanApprove: (allowed: boolean) => void;
  onAppearance: (change: { icon?: string; color?: string }) => void;
  filter: SendFilter;
  onFilter: (next: SendFilter) => void;
  availableLabels: string[];
  /** Invites from this account to this group that nobody answered yet. */
  sent: SyncInvite[];
  onInvite: (email: string) => Promise<void>;
  onRevoke: (inviteId: string) => void;
  onRemoveMember: (userId: string) => void;
  onLeave: () => void;
  onDelete: () => void;
  error: string | null;
  /** Set while the rules lie over the feed, which hides the button that opened them. */
  onClose?: () => void;
}> = ({
  group,
  selfUserId,
  autocopy,
  onAutocopy,
  showRemoved,
  onShowRemoved,
  onShareHistory,
  onMembersCanApprove,
  onAppearance,
  filter,
  onFilter,
  availableLabels,
  sent,
  onInvite,
  onRevoke,
  onRemoveMember,
  onLeave,
  onDelete,
  error,
  onClose,
}) => {
  const [person, setPerson] = useState("");
  /** The icon and color picked so far, while the picker is open. Nothing is sent before
   *  Save, because everyone in the group sees the change. */
  const [draft, setDraft] = useState<{ icon?: string; color?: string } | null>(null);
  /** Asking whether to delete or leave the group. */
  const [ending, setEnding] = useState(false);
  // Somebody removed a moment ago is off the list while the Undo toast is up,
  // even though the server has not been told yet and still lists them.
  const pendingGone = usePendingRemovals();
  const shownMembers = group.members.filter(
    (m) => !pendingGone.has(`member:${group.id}:${m.user_id}`),
  );
  // Waiting on a key is waiting on a person, not on the service, so say which
  // person: "a member" gives nobody to go and nudge. Any member who already has
  // the key can hand it over, so name whoever is online rather than the owner -
  // and when nobody is, name the owner, since minting a first key is only ever
  // theirs to do. Presence is live: a `group:presence-changed` event reloads
  // this list, so the wording flips on its own. A profile that never set a
  // display name falls back.
  const owner = group.members.find((m) => m.user_id === group.owner_id);
  const holderOnline = group.members.find(
    (m) => m.online && m.has_group_key && m.user_id !== selfUserId,
  );
  const nameOf = (m: GroupMember | undefined, fallback: string) =>
    m?.display_name?.trim() ? `${m.display_name.trim()}'s app` : fallback;
  const waitingReason = holderOnline
    ? `${nameOf(holderOnline, "Another member's app")} is online, so the key should land in a moment.`
    : `${nameOf(owner, "The owner's app")} is not running, and nobody else here has the key yet. It arrives on its own once someone opens the app, even if it only sits in the tray.`;

  // Escape leaves the picker, and only the picker. In a search with text, it empties that.
  const picking = draft !== null;
  useEffect(() => {
    if (!picking) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (e.target instanceof HTMLInputElement && e.target.value) return;
      e.stopPropagation();
      setDraft(null);
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [picking]);

  const searchable = shownMembers.length > PEOPLE_SHOWN;
  const found = person.trim().toLowerCase();
  const listed =
    searchable && found
      ? shownMembers.filter((m) => m.display_name.toLowerCase().includes(found))
      : shownMembers;
  const members = [...listed].sort(
    (a, b) =>
      Number(b.user_id === selfUserId) - Number(a.user_id === selfUserId) ||
      Number(b.online) - Number(a.online),
  );
  const memberCount = group.member_count - (group.members.length - shownMembers.length);
  const onlineCount = shownMembers.filter((m) => m.online).length;

  const memberRow = (m: GroupMember) => (
    <Member
      key={m.user_id}
      member={m}
      isSelf={m.user_id === selfUserId}
      onRemove={
        group.is_owner && m.user_id !== selfUserId
          ? () => onRemoveMember(m.user_id)
          : undefined
      }
    />
  );
  // The picker takes the column, with the header above it as the preview.
  const choosing = group.is_owner && draft !== null;
  const icon = draft?.icon ?? group.icon;
  const color = draft?.color ?? group.color;
  const changed = (icon || null) !== (group.icon || null) || (color || null) !== (group.color || null);
  // A search shows all it finds.
  const first = searchable && !found ? members.slice(0, PEOPLE_SHOWN) : members;
  const rest = members.slice(first.length);

  return (
    <>
      <header className="gp-head">
        <GroupAvatar id={group.id} icon={icon} color={color} />
        <span className="gp-head-text">
          <span className="gp-name">{group.name}</span>
          <span className="gp-sub">
            {choosing
              ? "Everyone here sees it"
              : `${memberCount} member${memberCount === 1 ? "" : "s"}, ${onlineCount} online`}
          </span>
        </span>
        {group.is_owner && !choosing && (
          <IconButton size="regular" label="Change icon and color" onClick={() => setDraft({})}>
            <PaletteIcon size="large" />
          </IconButton>
        )}
        {onClose && !choosing && (
          <IconButton size="regular" label="Close" onClick={onClose}>
            <CloseIcon size="large" />
          </IconButton>
        )}
      </header>

      <div className="sp-panel-scroll gp">
        {error && (
          <p className="gp-error" role="alert">
            {error}
          </p>
        )}

        {choosing && (
          <div className="gp-look">
            <GroupLookPicker
              id={group.id}
              icon={icon}
              color={color}
              onPick={(change) => setDraft((d) => ({ ...d, ...change }))}
            />
          </div>
        )}
        {!choosing && (
          <>
            {/* Everything in a group is encrypted under its key, so until the key
                arrives there is nothing here to read. Sharing is not blocked: the
                choice is held and sent when the key lands. Said once, here, so no
                control has to explain it. */}
            {!group.has_key && (
              <div className="gp-waiting">
                <span className="gp-waiting-title">Waiting for this group's key</span>
                <span>
                  {waitingReason} The feed stays empty until then. You can still
                  choose to share items here and they go out as soon as the key
                  arrives. You do not need to rejoin.
                </span>
              </div>
            )}

            <Block small title="People">
              {searchable && (
                <SearchField placeholder="Search people" value={person} onChange={setPerson} />
              )}
              {first.map(memberRow)}
              {rest.length > 0 && (
                <OpenRow name="group-people" label={`${rest.length} more`}>
                  {rest.map(memberRow)}
                </OpenRow>
              )}
              {members.length === 0 && (
                <p className="gp-none">
                  {found ? "No one here has that name." : "Just you so far."}
                </p>
              )}
            </Block>

            <Block small title="Invite">
              <InviteRows code={group.invite_code} sent={sent} onInvite={onInvite} onRevoke={onRevoke} />
            </Block>

            <Block small title="Items">
              <ToggleRow
                label="Copy new items in"
                desc="To your clipboard, on this device"
                active={autocopy}
                onToggle={() => onAutocopy(!autocopy)}
              />
              <ToggleRow
                label="Share new items out"
                desc={
                  filter.enabled && !group.has_key
                    ? "Held until this group's key arrives"
                    : "From all your devices"
                }
                active={filter.enabled}
                onToggle={() => onFilter({ ...filter, enabled: !filter.enabled })}
              >
                <ShareRules
                  filter={filter}
                  onFilter={onFilter}
                  availableLabels={availableLabels}
                />
              </ToggleRow>
              <ToggleRow
                label="Show removed items"
                desc="Who removed it, and when"
                active={showRemoved}
                onToggle={() => onShowRemoved(!showRemoved)}
              />
            </Block>

            {group.is_owner && (
              <Block small title="New members">
                <ToggleRow
                  label="Share earlier items"
                  desc="New members can read them"
                  active={group.share_history}
                  onToggle={() => onShareHistory(!group.share_history)}
                />
                <ToggleRow
                  label="Members can approve"
                  desc="Anyone here can let people in"
                  active={group.members_can_approve}
                  onToggle={() => onMembersCanApprove(!group.members_can_approve)}
                />
              </Block>
            )}

            <Block small title="This group">
              <div className="ui-row">
                {group.is_owner ? (
                  <RowInfo label="Delete this group" desc="Sharing stops for everyone" />
                ) : (
                  <RowInfo label="Leave this group" desc="You get no new items" />
                )}
                <Button
                  size="regular"
                  kind={group.is_owner ? "danger" : "fill"}
                  onClick={() => setEnding(true)}
                >
                  {group.is_owner ? "Delete" : "Leave"}
                </Button>
              </div>
            </Block>
          </>
        )}
      </div>

      {choosing && (
        <footer className="gp-foot">
          <Button onClick={() => setDraft(null)}>Cancel</Button>
          <Button
            kind="primary"
            disabled={!changed}
            onClick={() => {
              onAppearance(draft);
              setDraft(null);
            }}
          >
            Save
          </Button>
        </footer>
      )}

      <ConfirmDeleteDialog
        open={ending}
        title={group.is_owner ? `Delete ${group.name}?` : `Leave ${group.name}?`}
        message={
          group.is_owner
            ? "This stops sharing for everyone. Items already on their devices stay."
            : "New items stop reaching you. What you already have stays."
        }
        confirmLabel={group.is_owner ? "Delete group" : "Leave group"}
        noOptOut
        onCancel={() => setEnding(false)}
        onConfirm={() => {
          setEnding(false);
          (group.is_owner ? onDelete : onLeave)();
        }}
      />
    </>
  );
};
