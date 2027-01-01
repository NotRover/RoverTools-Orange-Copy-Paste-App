import React from "react";
import { labelColor, type Group } from "../../../types";
import { groupLook } from "../../../looks";
import { MemberFaces } from "../groups-screen/MemberFaces";
import { GroupAvatar } from "../groups-screen/GroupAvatar";
import type { GroupPeople } from "../../../hooks/useGroupPeople";
import { labelNameProblem } from "../../../labelNames";
import { LabelIcon } from "../../LabelIcon";
import { SidePicker } from "./SidePicker";

/* The two lists an item can be put in, for its menu and for its open screen. */

/** Why an item cannot be shared yet, or null if it can. */
export const shareProblem = (signedIn: boolean, groups: Group[]): string | null =>
  !signedIn
    ? "Sign in on the Account screen to share"
    : groups.length === 0
      ? "Create a group on the Groups screen first"
      : null;

/** Why it cannot go to the cloud, while signed out. */
export const CLOUD_PROBLEM = "Sign in on the Account screen to sync";

export const LabelPicker: React.FC<{
  available: string[];
  picked: string[];
  onToggle: (name: string) => void;
  /** Add a new label to the list. */
  onAdd?: (name: string) => void;
}> = ({ available, picked, onToggle, onAdd }) => (
  <SidePicker
    label="Labels"
    placeholder={onAdd ? "Find or add a label" : "Find a label"}
    rows={available.map((name) => ({
      key: name,
      name,
      active: picked.includes(name),
      mark: <LabelIcon name={name} />,
      hue: labelColor(name).fg,
      onPick: () => onToggle(name),
    }))}
    emptyText="No labels yet. Type a name to add one."
    onAdd={
      onAdd &&
      ((name) => {
        onAdd(name);
        onToggle(name);
      })
    }
    addProblem={(name) => labelNameProblem(name, available)}
  />
);

export const GroupPicker: React.FC<{
  groups: Group[];
  picked: string[];
  /** Who is in them, read before the list opens so that no face pops in. */
  people: GroupPeople | null;
  onToggle: (groupId: string) => void;
}> = ({ groups, picked, people, onToggle }) => (
  <SidePicker
    label="Groups"
    placeholder="Find a group"
    rows={groups.map((group) => ({
      key: group.id,
      name: group.name,
      active: picked.includes(group.id),
      hue: groupLook(group.id, group.icon, group.color).color.fill,
      mark: (
        <GroupAvatar id={group.id} icon={group.icon} color={group.color} size="sm" />
      ),
      extra: (
        <>
          {/* A group whose key has not arrived can still be picked: the choice
              is held and sent when the key lands. */}
          {!group.has_key && <span className="card-menu-pick-wait">waiting</span>}
          {people && (
            <MemberFaces
              members={people.members.get(group.id) ?? []}
              selfUserId={people.me}
              memberCount={group.member_count}
            />
          )}
        </>
      ),
      tooltip: group.has_key
        ? undefined
        : "Waiting for this group's key. Your choice is kept and sent when it arrives.",
      onPick: () => onToggle(group.id),
    }))}
  />
);
