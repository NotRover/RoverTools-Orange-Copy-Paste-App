import React, { useState } from "react";
import { formatWhen, timeChoices, toInputValue } from "../../reminders";
import "./whenPicker.css";

/**
 * Choose when a reminder comes: a one-click time, or any date and time.
 * `value` is epoch ms, or null while nothing valid is chosen.
 */
const WhenPicker: React.FC<{
  value: number | null;
  onChange: (at: number | null) => void;
}> = ({ value, onChange }) => {
  // Fixed while the picker is open, so a button's time does not move.
  const [choices] = useState(timeChoices);
  const picked = choices.find((c) => c.at === value);
  const [custom, setCustom] = useState(value !== null && !picked);

  return (
    <div className="when">
      <div className="when-choices" role="group" aria-label="When to remind you">
        {choices.map((c) => {
          const on = !custom && c === picked;
          return (
            <button
              key={c.key}
              type="button"
              className={`when-choice${on ? " when-choice--on" : ""}`}
              aria-pressed={on}
              onClick={() => {
                setCustom(false);
                onChange(c.at);
              }}
            >
              {c.label}
            </button>
          );
        })}
        <button
          type="button"
          className={`when-choice${custom ? " when-choice--on" : ""}`}
          aria-pressed={custom}
          onClick={() => setCustom(true)}
        >
          Pick a time
        </button>
      </div>
      {custom ? (
        <input
          type="datetime-local"
          className="when-input"
          aria-label="Date and time"
          min={toInputValue(Date.now())}
          defaultValue={value === null ? "" : toInputValue(value)}
          onChange={(e) => {
            const at = new Date(e.target.value).getTime();
            onChange(Number.isNaN(at) ? null : at);
          }}
        />
      ) : (
        value !== null && <span className="when-at">{formatWhen(value)}</span>
      )}
    </div>
  );
};

export default WhenPicker;
