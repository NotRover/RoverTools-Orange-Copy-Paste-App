import React, { useEffect, useRef, useState } from "react";
import type {
  Group,
  GroupJoinRequest,
  PendingJoin,
  SendFilter,
  SyncInvite,
} from "../../../types";
import { prefetchGroup } from "../../../reads";
import { Button } from "../../../design/Button";
import { SearchField, TextField } from "../../../design/Fields";
import { Block, IconTile, OpenRow } from "../../../design/Rows";
import { ChipRow, FilterChip } from "../clipboard-screen/search-filter/FilterParts";
import { UserAvatar } from "../../UserAvatar";
import {
  ClipboardPasteIcon,
  ClockIcon,
  CrownIcon,
  LinkIcon,
  MailIcon,
  PlusIcon,
  ShareIcon,
} from "../../icons";
import GroupAvatar from "./GroupAvatar";
import { InviteRows } from "./InviteRows";
import MemberFaces from "./MemberFaces";
import { NewGroup, type NewGroupChoice } from "./NewGroup";
import { inviteExpiry } from "./inviteExpiry";
import "./GroupList.css";

/** The row at the end of the list that is open. One at a time: there is no room for two. */
export type FootRow = "invites" | "create" | "join";

/** Which groups the list shows, on top of the search. */
type Show = "all" | "active" | "yours" | "auto";

const SHOWS: { value: Show; label: string; title?: string }[] = [
  { value: "all", label: "All" },
  { value: "active", label: "Active", title: "Someone else is online" },
  { value: "yours", label: "Yours", title: "Groups you own" },
  { value: "auto", label: "Auto", title: "Copies or shares new items by itself" },
];

/** Somebody waits for a yes or a no. */
const Ask: React.FC<{
  picture: React.ReactNode;
  title: string;
  text: string;
  yes: string;
  disabled: boolean;
  onYes: () => void;
  onNo: () => void;
}> = ({ picture, title, text, yes, disabled, onYes, onNo }) => (
  <div className="gl-ask">
    <div className="gl-ask-who">
      {picture}
      <span className="gl-text">
        <span className="gl-name">{title}</span>
        <span className="gl-meta gl-meta--wrap">{text}</span>
      </span>
    </div>
    <div className="gl-ask-buttons">
      <Button kind="primary" size="regular" disabled={disabled} onClick={onYes}>
        {yes}
      </Button>
      <Button size="regular" disabled={disabled} onClick={onNo}>
        Decline
      </Button>
    </div>
  </div>
);

const JoinForm: React.FC<{
  signedIn: boolean;
  loading: boolean;
  onJoin: (code: string) => void;
  onClose: () => void;
  /** Code from an opened invite link; shown for the user to confirm, never sent on its own. */
  initialCode: string;
}> = ({ signedIn, loading, onJoin, onClose, initialCode }) => {
  const [code, setCode] = useState(initialCode);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  const ready = signedIn && !!code.trim() && !loading;
  const submit = () => {
    if (ready) onJoin(code.trim());
  };
  return (
    <div className="gl-form">
      <TextField
        ref={input}
        placeholder="Invite code or link"
        value={code}
        onChange={(e) => setCode(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") submit();
          if (e.key === "Escape") onClose();
        }}
      />
      {!signedIn && <p className="gl-meta gl-meta--wrap">Sign in on the Account screen first.</p>}
      <Button kind="primary" disabled={!ready} onClick={submit}>
        {loading ? "Joining..." : "Join"}
      </Button>
    </div>
  );
};

/** Your own presence does not count: it is true in every group. */
export const isActive = (group: Group, selfUserId: string | null) =>
  group.members.some((m) => m.online && m.user_id !== selfUserId);

/** The left column: the user's groups, then invites to answer and the ways to
 *  another group. */
export const GroupList: React.FC<{
  groups: Group[];
  /** Given when there is no group at all: what to say about that. This is then the whole
   *  screen, not a column. */
  start: React.ReactNode;
  /** Whether a group can be made or joined now. */
  canAdd: boolean;
  selectedId: string | null;
  onSelect: (id: string) => void;
  itemCounts: Record<string, number>;
  autocopy: Record<string, boolean>;
  sendFilters: Record<string, SendFilter>;
  /** Groups this account asked to join and is not in yet. */
  waiting: PendingJoin[];
  invites: SyncInvite[];
  /** People who used a code or a link. Only for someone who may approve them. */
  requests: GroupJoinRequest[];
  selfUserId: string | null;
  error: string | null;
  open: FootRow | null;
  onOpen: (row: FootRow | null) => void;
  /** The group made a moment ago, while its row still offers to invite people. */
  created: Group | undefined;
  sentToCreated: SyncInvite[];
  onInvite: (email: string) => Promise<void>;
  onRevoke: (inviteId: string) => void;
  joinPrefill: string;
  formLoading: boolean;
  onCreate: (group: NewGroupChoice) => void;
  onJoin: (code: string) => void;
  onAccept: (inviteId: string) => void;
  onDecline: (inviteId: string) => void;
  onApprove: (request: GroupJoinRequest) => void;
  onTurnDown: (request: GroupJoinRequest) => void;
}> = ({
  groups,
  start,
  canAdd,
  selectedId,
  onSelect,
  itemCounts,
  autocopy,
  sendFilters,
  waiting,
  invites,
  requests,
  selfUserId,
  error,
  open,
  onOpen,
  created,
  sentToCreated,
  onInvite,
  onRevoke,
  joinPrefill,
  formLoading,
  onCreate,
  onJoin,
  onAccept,
  onDecline,
  onApprove,
  onTurnDown,
}) => {
  // Auth, not connectivity: answering and creating need an account.
  const signedIn = selfUserId !== null;
  const text = (t: string) => (signedIn ? t : "Sign in on the Account screen to answer");
  const [query, setQuery] = useState("");
  const [show, setShow] = useState<Show>("all");
  const q = query.trim().toLowerCase();
  const matches = (words: string | null | undefined) =>
    !q || (words ?? "").toLowerCase().includes(q);
  /** The first other person here that the search finds. */
  const foundPerson = (group: Group) =>
    group.members.find(
      (m) => m.user_id !== selfUserId && m.display_name && matches(m.display_name),
    );

  // Requests first: somebody is waiting on a door only this user can open.
  const asks = [
    ...requests.filter((r) => matches(`${r.display_name} ${r.group_name}`)).map((r) => (
      <Ask
        key={r.id}
        picture={
          <UserAvatar
            className="gl-person"
            url={r.avatar_url}
            label={r.display_name}
            glyphSize="large"
          />
        }
        title={r.display_name || "Someone"}
        text={text(`Wants to join ${r.group_name}`)}
        yes="Approve"
        disabled={!signedIn}
        onYes={() => onApprove(r)}
        onNo={() => onTurnDown(r)}
      />
    )),
    ...invites.filter((i) => matches(`${i.inviter_name} ${i.group_name}`)).map((i) => (
      <Ask
        key={i.id}
        picture={<GroupAvatar id={i.group_id} />}
        title={i.group_name}
        text={text(
          `${i.inviter_name || "Someone"} invited you. ${inviteExpiry(i.expires_at)}.`,
        )}
        yes="Accept"
        disabled={!signedIn}
        onYes={() => onAccept(i.id)}
        onNo={() => onDecline(i.id)}
      />
    )),
  ];
  // All answered: the next one to come in starts behind its row again.
  const answered = requests.length + invites.length === 0;
  useEffect(() => {
    if (answered && open === "invites") onOpen(null);
  });
  const foot = (row: FootRow) => ({
    // Not one name for all: `open` closes the others.
    name: `group-foot-${row}`,
    open: open === row,
    // A row also reports what `open` made it do, which is no news.
    onToggle: (to: boolean) => {
      if (to !== (open === row)) onOpen(to ? row : null);
    },
  });

  const othersHere = (g: Group) => isActive(g, selfUserId);
  const inShow: Record<Show, (g: Group) => boolean> = {
    all: () => true,
    active: othersHere,
    yours: (g) => g.is_owner,
    auto: (g) => !!autocopy[g.id] || !!sendFilters[g.id]?.enabled,
  };
  const shown = groups.filter(
    (g) => inShow[show](g) && (matches(g.name) || foundPerson(g)),
  );
  const active = shown.filter(othersHere);
  const quiet = shown.filter((g) => !othersHere(g));
  const asked = show === "all" ? waiting.filter((p) => matches(p.group_name)) : [];

  const row = (group: Group) => {
    const items = itemCounts[group.id] ?? 0;
    const person = q && !matches(group.name) ? foundPerson(group) : undefined;
    return (
      <button
        key={group.id}
        type="button"
        className={`ui-press gl-group${group.id === selectedId ? " active" : ""}`}
        aria-current={group.id === selectedId}
        onPointerEnter={() => void prefetchGroup(group.id)}
        onClick={() => onSelect(group.id)}
      >
        <GroupAvatar id={group.id} icon={group.icon} color={group.color} />
        <span className="gl-text">
          <span className="gl-line">
            <span className="gl-name">{group.name}</span>
            {group.is_owner && (
              <span
                className="gl-crown"
                aria-label="You own this group"
                data-tooltip="You own this group"
                data-tooltip-pos="below"
              >
                <CrownIcon size="medium" />
              </span>
            )}
            <span className="gl-flags">
              {autocopy[group.id] && (
                <span
                  data-tooltip="Copies new items to your clipboard"
                  data-tooltip-pos="left"
                >
                  <ClipboardPasteIcon />
                </span>
              )}
              {sendFilters[group.id]?.enabled && (
                <span data-tooltip="Shares your new items" data-tooltip-pos="left">
                  <ShareIcon />
                </span>
              )}
            </span>
          </span>
          <span className="gl-line">
            <span className="gl-meta">
              {person
                ? `With ${person.display_name}`
                : `${items} item${items === 1 ? "" : "s"}`}
            </span>
            {/* A person's name found by the search needs the room. */}
            {!person && (
              <span className="gl-faces">
                <MemberFaces
                  members={group.members}
                  selfUserId={selfUserId}
                  memberCount={group.member_count}
                />
              </span>
            )}
          </span>
        </span>
      </button>
    );
  };

  // The groups fold away, so that the form takes their place instead of covering them.
  const making = open === "create";
  const alone = !!start;
  return (
    <>
      {groups.length > 0 && (
        <div className={`ui-fold${making ? "" : " open"}`} inert={making}>
          <div>
            <div className="gl-search">
              <SearchField
                placeholder="Search groups and people"
                value={query}
                onChange={setQuery}
              />
              <ChipRow>
                {SHOWS.map(({ value, label, title }) => (
                  <FilterChip
                    key={value}
                    label={label}
                    title={title}
                    on={show === value}
                    onToggle={() => setShow(value)}
                  />
                ))}
              </ChipRow>
            </div>
          </div>
        </div>
      )}
      <div className={`sp-panel-scroll gl${making ? " gl--making" : ""}${alone ? " gl--alone" : ""}`}>
        {error && (
          <p className="gl-error" role="alert">
            {error}
          </p>
        )}

        <div className={`ui-fold gl-list${making ? "" : " open"}`} inert={making}>
          <div>
            {start}
            {active.length > 0 && (
              <Block small title="Active now" count={active.length}>
                {active.map(row)}
              </Block>
            )}
            {quiet.length > 0 && (
              <Block small title="Quiet" count={quiet.length}>
                {quiet.map(row)}
              </Block>
            )}
            {/* Not memberships yet, so there is nothing to open. */}
            {asked.length > 0 && (
              <Block small title="Asked to join" count={asked.length}>
                {asked.map((p) => (
                  <div key={p.group_id} className="ui-row gl-group gl-group--waiting">
                    <GroupAvatar id={p.group_id} />
                    <span className="gl-text">
                      <span className="gl-name">{p.group_name}</span>
                      <span className="gl-meta">Waiting to be let in</span>
                    </span>
                    <span className="gl-flags">
                      <ClockIcon />
                    </span>
                  </div>
                ))}
              </Block>
            )}

            {(q || show !== "all") &&
              shown.length + asked.length === 0 &&
              !(q && asks.length > 0) && (
                <p className="gl-none">
                  {q ? "No group or person has that name." : "No groups like that right now."}
                </p>
              )}
          </div>
        </div>

        <div className="gl-add">
          <Block small={!alone}>
            {asks.length > 0 && (
              <OpenRow
                {...foot("invites")}
                lead={
                  <IconTile>
                    <MailIcon size="large" />
                  </IconTile>
                }
                label={
                  <>
                    {invites.length > 0 ? "Invites" : "Requests"}
                    <span className="gl-asks-count">{asks.length}</span>
                  </>
                }
              >
                <div className="gl-asks">{asks}</div>
              </OpenRow>
            )}
            {!canAdd && !open ? null : created ? (
              <OpenRow
                {...foot("create")}
                lead={<GroupAvatar id={created.id} icon={created.icon} color={created.color} />}
                label={created.name}
                desc="Now invite people"
              >
                <InviteRows
                  code={created.invite_code}
                  sent={sentToCreated}
                  onInvite={onInvite}
                  onRevoke={onRevoke}
                />
                <div className="gl-form">
                  <Button onClick={() => onOpen(null)}>Done</Button>
                </div>
              </OpenRow>
            ) : (
              <OpenRow
                {...foot("create")}
                lead={
                  <IconTile>
                    <PlusIcon size="large" />
                  </IconTile>
                }
                label="Create a group"
                desc={alone && "Choose its name, color and icon"}
              >
                {open === "create" && (
                  <NewGroup
                    signedIn={signedIn}
                    loading={formLoading}
                    onCreate={onCreate}
                    onClose={() => onOpen(null)}
                  />
                )}
              </OpenRow>
            )}
            {(canAdd || open) && (
              <OpenRow
                {...foot("join")}
                lead={
                  <IconTile>
                    <LinkIcon size="large" />
                  </IconTile>
                }
                label="Join a group"
                desc={alone && "With an invite code or link"}
              >
                {open === "join" && (
                  <JoinForm
                    key={joinPrefill}
                    signedIn={signedIn}
                    loading={formLoading}
                    onJoin={onJoin}
                    onClose={() => onOpen(null)}
                    initialCode={joinPrefill}
                  />
                )}
              </OpenRow>
            )}
          </Block>
        </div>
      </div>
    </>
  );
};
