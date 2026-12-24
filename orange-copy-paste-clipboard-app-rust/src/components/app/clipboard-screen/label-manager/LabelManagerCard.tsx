import React, { useEffect, useRef, useState } from "react";
import { useClickOutside } from "../../../../hooks/useClickOutside";
import type { ClipboardEntry } from "../../../../types";
import { PinIcon } from "../../../entry-types/EntryTypePill";
import {
  LABEL_COLORS,
  labelColor,
  labelColorIndex,
  setLabelColorIndex,
} from "../../../../types";
import { TagIcon, SaveStarIcon, CloseIcon, KeyIcon } from "../../../icons";
import { labelNameProblem, MAX_LABEL_LENGTH } from "../../../../labelNames";
import "./LabelManagerCard.css";

const TagIconEl = <TagIcon />;
const SaveIconEl = <SaveStarIcon size={11} filled />;
const KeyIconEl = <KeyIcon size={11} strokeWidth={2.4} />;

interface LabelManagerCardProps {
  labels: string[];
  entries: ClipboardEntry[];
  onAddLabel: (name: string) => void;
  onDeleteLabel: (name: string) => void;
  onRenameLabel: (oldName: string, newName: string) => void;
  onClose: () => void;
}

const LabelManagerCard: React.FC<LabelManagerCardProps> = ({
  labels,
  entries,
  onAddLabel,
  onDeleteLabel,
  onRenameLabel,
  onClose,
}) => {
  const [inputValue, setInputValue] = useState("");
  const [error, setError] = useState("");
  const [selectedLabel, setSelectedLabel] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const labelListRef = useRef<HTMLDivElement>(null);
  const prevLabelCountRef = useRef(labels.length);

  const isRenaming = selectedLabel !== null;

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    const prevCount = prevLabelCountRef.current;
    const nextCount = labels.length;
    prevLabelCountRef.current = nextCount;

    if (nextCount <= prevCount) return;

    const listEl = labelListRef.current;
    if (!listEl) return;

    requestAnimationFrame(() => {
      listEl.scrollTop = listEl.scrollHeight;
    });
  }, [labels]);

  // Deselect if selected label was removed externally
  useEffect(() => {
    if (selectedLabel && !labels.includes(selectedLabel)) {
      setSelectedLabel(null);
      setInputValue("");
      setError("");
    }
  }, [labels, selectedLabel]);

  // Close on outside click (this card only mounts while open)
  useClickOutside(cardRef, true, onClose);

  const validate = (
    trimmed: string,
    excludeFromDuplicateCheck?: string,
  ): string | null => {
    if (!trimmed) return isRenaming ? "Name required" : null;
    return labelNameProblem(
      trimmed,
      labels.filter((g) => g !== excludeFromDuplicateCheck),
    );
  };

  const handleSubmit = () => {
    const trimmed = inputValue.trim();
    if (!trimmed && !isRenaming) return;

    if (isRenaming && selectedLabel) {
      // Same name — no-op
      if (trimmed === selectedLabel) return;
      const err = validate(trimmed, selectedLabel);
      if (err) {
        setError(err);
        return;
      }
      onRenameLabel(selectedLabel, trimmed);
      setSelectedLabel(trimmed);
      setInputValue(trimmed);
      setError("");
    } else {
      const err = validate(trimmed);
      if (err) {
        setError(err);
        return;
      }
      onAddLabel(trimmed);
      setInputValue("");
      setError("");
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      handleSubmit();
    }
    if (e.key === "Escape") {
      if (isRenaming) {
        setSelectedLabel(null);
        setInputValue("");
        setError("");
      } else {
        onClose();
      }
    }
  };

  const handleSelectLabel = (name: string) => {
    if (selectedLabel === name) {
      setSelectedLabel(null);
      setInputValue("");
      setError("");
    } else {
      setSelectedLabel(name);
      setInputValue(name);
      setError("");
    }
    requestAnimationFrame(() => inputRef.current?.focus());
  };

  const selectedGc = selectedLabel ? labelColor(selectedLabel) : null;
  const selectedColorIdx = selectedLabel ? labelColorIndex(selectedLabel) : -1;

  return (
    <div className="gm-card" ref={cardRef}>
      <div className="gm-header">
        {TagIconEl}
        <span className="gm-title">Manage Labels</span>
        <span className="gm-count">{labels.length}</span>
      </div>

      {/* Label list */}
      <div
        className="gm-label-list"
        ref={labelListRef}
        onClick={(e) => {
          // Deselect when clicking the empty background of the list
          if (
            e.target === e.currentTarget ||
            (e.target as HTMLElement).classList.contains("gm-chip-list")
          ) {
            setSelectedLabel(null);
            setInputValue("");
            setError("");
          }
        }}
      >
        {/* System label: Pinned */}
        <div className="gm-label-row gm-label-row--system">
          <span className="gm-label-icon gm-label-icon--pinned">{PinIcon}</span>
          <span className="gm-row-name">Pinned</span>
          <span className="gm-label-badge">System</span>
          <span className="gm-row-count">
            {entries.filter((e) => e.pinned).length}
          </span>
        </div>

        {/* System label: Saved */}
        <div className="gm-label-row gm-label-row--system">
          <span className="gm-label-icon gm-label-icon--saved">
            {SaveIconEl}
          </span>
          <span className="gm-row-name">Saved</span>
          <span className="gm-label-badge">System</span>
          <span className="gm-row-count">
            {entries.filter((e) => e.labels.includes("Saved")).length}
          </span>
        </div>

        {/* System label: Secret */}
        <div className="gm-label-row gm-label-row--system">
          <span className="gm-label-icon gm-label-icon--secret">
            {KeyIconEl}
          </span>
          <span className="gm-row-name">Secret</span>
          <span className="gm-label-badge">System</span>
          <span className="gm-row-count">
            {entries.filter((e) => e.labels.includes("Secret")).length}
          </span>
        </div>

        {/* User labels as chips (sorted alphabetically) */}
        {labels.length > 0 && (
          <div className="gm-chip-list">
            {[...labels]
              .sort((a, b) => a.localeCompare(b))
              .map((label) => {
                const count = entries.filter((e) =>
                  e.labels.includes(label),
                ).length;
                const gc = labelColor(label);
                const isSelected = selectedLabel === label;
                return (
                  <button
                    key={label}
                    className={`gm-chip${isSelected ? " gm-chip--selected" : ""}`}
                    style={{
                      background: isSelected ? gc.bg : undefined,
                      color: gc.fg,
                    }}
                    onClick={() => handleSelectLabel(label)}
                  >
                    <span
                      className="gm-chip-dot"
                      style={{ background: gc.fg }}
                    />
                    <span className="gm-chip-name">{label}</span>
                    <span className="gm-chip-count">{count}</span>
                  </button>
                );
              })}
          </div>
        )}
      </div>

      {/* Detail panel for selected label (color picker + delete only) */}
      {selectedLabel && selectedGc && (
        <>
          <div className="gm-divider" />
          <div className="gm-detail-panel">
            <div className="gm-detail-row">
              <span
                className="gm-detail-dot"
                style={{ background: selectedGc.fg }}
              />
              <span className="gm-detail-label">{selectedLabel}</span>
              <button
                className="gm-detail-delete"
                onClick={() => {
                  onDeleteLabel(selectedLabel);
                  setSelectedLabel(null);
                  setInputValue("");
                  setError("");
                }}
                title="Delete label"
              >
                <CloseIcon size={10} />
              </button>
            </div>

            {/* Color picker */}
            <div className="gm-detail-colors">
              {LABEL_COLORS.map((c, i) => (
                <button
                  key={i}
                  className={`gm-color-swatch${i === selectedColorIdx ? " gm-color-swatch--active" : ""}`}
                  style={{ background: c.fg }}
                  onClick={() => {
                    setLabelColorIndex(selectedLabel, i);
                    // Force re-render by deselecting/reselecting
                    setSelectedLabel(null);
                    requestAnimationFrame(() =>
                      setSelectedLabel(selectedLabel),
                    );
                  }}
                />
              ))}
            </div>
          </div>
        </>
      )}

      <div className="gm-divider" />

      {/* Unified input: Add or Rename */}
      <div className="gm-add-row">
        <input
          ref={inputRef}
          type="text"
          className={`gm-add-input${error ? " gm-add-input--error" : ""}`}
          placeholder={isRenaming ? "Rename label..." : "New label name..."}
          value={inputValue}
          onChange={(e) => {
            setInputValue(e.target.value);
            if (error) setError("");
          }}
          onKeyDown={handleKeyDown}
          maxLength={MAX_LABEL_LENGTH}
        />
        <button
          className="gm-add-btn"
          onClick={handleSubmit}
          disabled={!inputValue.trim()}
        >
          {isRenaming ? "Save" : "Add"}
        </button>
      </div>
      {error && <span className="gm-error">{error}</span>}
    </div>
  );
};

export default LabelManagerCard;
