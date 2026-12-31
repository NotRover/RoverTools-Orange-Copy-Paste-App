import React from "react";
import type { Group } from "../../../types";
import { Block, RowInfo } from "../../../design/Rows";
import { ChevronRightIcon } from "../../icons";
import GroupAvatar from "./GroupAvatar";
import { isActive } from "./GroupList";
import "./GroupsStart.css";

const GROUPS_SHOWN = 5;

export const StartHead: React.FC<{ title: string; text: string }> = ({ title, text }) => (
  <header className="gs-head">
    <h2 className="gs-title">{title}</h2>
    <p className="gs-text">{text}</p>
  </header>
);

/** The middle of the Groups screen until a group is opened for the first time. */
export const GroupsStart: React.FC<{
  groups: Group[];
  itemCounts: Record<string, number>;
  selfUserId: string | null;
  onSelect: (id: string) => void;
}> = ({ groups, itemCounts, selfUserId, onSelect }) => {
  const first = [
    ...groups.filter((g) => isActive(g, selfUserId)),
    ...groups.filter((g) => !isActive(g, selfUserId)),
  ].slice(0, GROUPS_SHOWN);
  return (
    <div className="gs">
      <div className="gs-in">
        <StartHead
          title="Open a group"
          text="See what is shared in it, and share something yourself."
        />
        <Block>
          {first.map((g) => {
            const items = itemCounts[g.id] ?? 0;
            return (
              // The div is the tile; a button draws only its hover on it.
              <div key={g.id}>
                <button type="button" className="ui-press" onClick={() => onSelect(g.id)}>
                  <span className="ui-open-lead">
                    <GroupAvatar id={g.id} icon={g.icon} color={g.color} />
                    <RowInfo
                      label={g.name}
                      desc={`${items} item${items === 1 ? "" : "s"}, ${g.member_count} member${g.member_count === 1 ? "" : "s"}`}
                    />
                  </span>
                  <ChevronRightIcon size="large" className="ui-open-arrow" />
                </button>
              </div>
            );
          })}
        </Block>
      </div>
    </div>
  );
};
