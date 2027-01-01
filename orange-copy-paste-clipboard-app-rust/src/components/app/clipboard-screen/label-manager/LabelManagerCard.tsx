import React, { useEffect, useRef, useState } from "react";
import { useClickOutside } from "../../../../hooks/useClickOutside";
import type { ClipboardEntry } from "../../../../types";
import {
  labelColor,
  labelColorKey,
  labelHasLook,
  labelIconKey,
  setLabelLook,
} from "../../../../types";
import { labelNameProblem, MAX_LABEL_LENGTH } from "../../../../labelNames";
import { LOOK_COLORS, LOOK_ICONS } from "../../../../looks";
import { DotMark, LabelIcon } from "../../../LabelIcon";
import { ColorSwatches, IconChoice } from "../../groups-screen/GroupAvatar";
import {
  ChevronRightIcon,
  CloseIcon,
  KeyIcon,
  PinIcon,
  PlusIcon,
  SaveStarIcon,
  TagIcon,
  TrashIcon,
} from "../../../icons";
import { Button, IconButton } from "../../../../design/Button";
import { TextField } from "../../../../design/Fields";
import { useCloseOnEscape } from "../../view-toolbar/ViewToolbar";
import "../../../../design/panel.css";
import "./LabelManagerCard.css";

interface LabelManagerCardProps {
  labels: string[];
  entries: ClipboardEntry[];
  onAddLabel: (name: string) => void;
  onDeleteLabel: (name: string) => void;
  onRenameLabel: (oldName: string, newName: string) => void;
  onClose: () => void;
}

/** The icon picked so far, on a tile in the color picked so far. */
const LookPreview: React.FC<{ icon: string; hue: string }> = ({ icon, hue }) => {
  const Icon = LOOK_ICONS.find((i) => i.key === icon)?.Icon;
  return (
    <span
      className="group-avatar group-avatar--md"
      style={{ "--group-hue": hue } as React.CSSProperties}
      aria-hidden
    >
      {Icon ? <Icon /> : <DotMark />}
    </span>
  );
};

/** What a new label starts with: the tag, in a color no other label has yet. */
function startLook(labels: string[]) {
  const taken = labels.map(labelColorKey);
  const free = LOOK_COLORS.filter((c) => !taken.includes(c.key));
  const from = free.length > 0 ? free : LOOK_COLORS;
  return { icon: "tag", color: from[Math.floor(Math.random() * from.length)].key };
}

/** Name, color and icon of a label on one page: a new one, or `label`. The look of
 *  an existing label changes as it is picked; its name is saved with the button. */
const LabelEditor: React.FC<{
  label: string | null;
  labels: string[];
  onSave: (name: string, look: { icon: string; color: string }) => void;
  onDelete: () => void;
  onBack: () => void;
}> = ({ label, labels, onSave, onDelete, onBack }) => {
  const [name, setName] = useState(label ?? "");
  const [error, setError] = useState("");
  const [draft, setDraft] = useState(() => startLook(labels));
  // An existing look is read from localStorage on render; a pick redraws it.
  const [, redraw] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => input.current?.focus(), []);

  const icon = label ? labelIconKey(label) : draft.icon;
  const color = label ? labelColorKey(label) : draft.color;
  const hue = label
    ? labelColor(label).fg
    : LOOK_COLORS.find((c) => c.key === draft.color)!.fill;

  const pick = (change: { icon?: string; color?: string }) => {
    if (label) {
      setLabelLook(label, change);
      redraw((n) => n + 1);
    } else {
      setDraft((d) => ({ ...d, ...change }));
    }
  };

  const trimmed = name.trim();
  const ready = !!trimmed && trimmed !== label;
  return (
    <form
      className="gm-edit"
      onSubmit={(e) => {
        e.preventDefault();
        if (!ready) return;
        const problem = labelNameProblem(trimmed, labels.filter((l) => l !== label));
        if (problem) setError(problem);
        else onSave(trimmed, draft);
      }}
    >
      <div className="gm-head">
        <IconButton label="Back to labels" size="regular" onClick={onBack}>
          <ChevronRightIcon size="xlarge" className="gm-back" />
        </IconButton>
        <b className="ui-panel-title">{label ? "Edit label" : "New label"}</b>
        {label && (
          <Button kind="danger" size="small" onClick={onDelete}>
            <TrashIcon />
            Delete
          </Button>
        )}
      </div>

      <div className="gm-name">
        <LookPreview icon={icon} hue={hue} />
        <TextField
          ref={input}
          aria-label="Label name"
          aria-invalid={!!error}
          placeholder="Label name"
          value={name}
          onChange={(e) => {
            setName(e.target.value);
            setError("");
          }}
          maxLength={MAX_LABEL_LENGTH}
        />
      </div>
      {error && <span className="gm-error">{error}</span>}

      <ColorSwatches color={color} onPick={(key) => pick({ color: key })} />
      <IconChoice icon={icon} hue={hue} dot onPick={(key) => pick({ icon: key })} />

      <div className="gm-foot">
        {label && labelHasLook(label) && (
          <Button size="regular" onClick={() => pick({ icon: "", color: "" })}>
            Default look
          </Button>
        )}
        <Button type="submit" kind="primary" size="regular" disabled={!ready}>
          {label ? "Save name" : "Create label"}
        </Button>
      </div>
    </form>
  );
};

/** Four lines of two, with New label as the last. */
const ALL_SHOWN = 8;

const items = (n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? "item" : "items"}`;

/** The labels: the ones a person made as tiles, then the app's own. A label
 *  opens on a page of its own in the same card, and so does a new one. */
const LabelManagerCard: React.FC<LabelManagerCardProps> = ({
  labels,
  entries,
  onAddLabel,
  onDeleteLabel,
  onRenameLabel,
  onClose,
}) => {
  /** The label that is open, `null` for a new one. */
  const [open, setOpen] = useState<string | null | undefined>(undefined);
  /** The label that was just saved, to have it in view. */
  const [saved, setSaved] = useState("");
  const cardRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const newRef = useRef<HTMLButtonElement>(null);

  // This card only mounts while open.
  useClickOutside(cardRef, true, onClose);

  // One that is deleted elsewhere meanwhile has no page any more.
  const editing = open !== undefined && (open === null || labels.includes(open));

  // Enter starts a new label, both at first and after one is saved.
  useEffect(() => {
    if (!editing) newRef.current?.focus({ preventScroll: true });
  }, [editing]);

  useEffect(() => {
    if (!saved || editing) return;
    listRef.current
      ?.querySelector(`[data-label="${CSS.escape(saved)}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [saved, editing, labels]);

  const withLabel = (name: string) => entries.filter((e) => e.labels.includes(name)).length;
  const back = () => setOpen(undefined);
  useCloseOnEscape(editing ? back : onClose, false);

  /** Too many to show at once: the list scrolls, and the new one stays under it. */
  const many = labels.length >= ALL_SHOWN;
  const newLabel = (
    <button
      ref={newRef}
      type="button"
      className="gm-tile gm-tile--new"
      onClick={() => setOpen(null)}
    >
      <PlusIcon size="xlarge" />
      <span>
        <b>New label</b>
        {labels.length === 0 && <small>Sort what you copy</small>}
      </span>
    </button>
  );

  return (
    <div
      className="gm-card ui-float ui-float-tile ui-panel"
      ref={cardRef}
    >
      {editing ? (
        <LabelEditor
          key={open ?? ""}
          label={open ?? null}
          labels={labels}
          onBack={back}
          onDelete={() => {
            if (open) onDeleteLabel(open);
            back();
          }}
          onSave={(name, look) => {
            if (open) {
              onRenameLabel(open, name);
            } else {
              setLabelLook(name, look);
              onAddLabel(name);
            }
            setSaved(name);
            back();
          }}
        />
      ) : (
        <>
          <div className="ui-panel-head">
            <TagIcon size="large" className="ui-panel-head-icon" />
            <span className="ui-panel-title">Labels</span>
            <IconButton
              label="Close"
              size="regular"
              className="gm-close"
              data-tooltip-pos="below"
              onClick={onClose}
            >
              <CloseIcon size="large" />
            </IconButton>
          </div>

          <h3 className="ui-panel-heading">
            Your labels
            {labels.length > 0 && <span className="ui-panel-count">{labels.length}</span>}
          </h3>
          <div ref={listRef} className="gm-list">
            {[...labels]
              .sort((a, b) => a.localeCompare(b))
              .map((label) => (
                <button
                  key={label}
                  type="button"
                  className="gm-tile"
                  data-label={label}
                  style={{ "--hue": labelColor(label).fg } as React.CSSProperties}
                  aria-label={`Edit ${label}`}
                  onClick={() => setOpen(label)}
                >
                  <LabelIcon name={label} size="xlarge" />
                  <span>
                    <b>{label}</b>
                    <small>{items(withLabel(label))}</small>
                  </span>
                </button>
              ))}
            {!many && newLabel}
          </div>
          {many && newLabel}

          <h3 className="ui-panel-heading">Built in</h3>
          <div className="ui-panel-tiles">
            {[
              {
                name: "Pinned",
                hue: "var(--accent)",
                icon: <PinIcon size="regular" />,
                count: entries.filter((e) => e.pinned).length,
              },
              {
                name: "Saved",
                hue: "var(--green)",
                icon: <SaveStarIcon filled />,
                count: withLabel("Saved"),
              },
              {
                name: "Secret",
                hue: "var(--secret)",
                icon: <KeyIcon />,
                count: withLabel("Secret"),
              },
            ].map(({ name, hue, icon, count }) => (
              <div key={name} className="ui-panel-tile">
                <span className="ui-panel-tile-icon" style={{ color: hue }}>{icon}</span>
                <span className="ui-panel-tile-name">{name}</span>
                <span className="ui-panel-tile-count">{count.toLocaleString("en-US")}</span>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
};

export default LabelManagerCard;
