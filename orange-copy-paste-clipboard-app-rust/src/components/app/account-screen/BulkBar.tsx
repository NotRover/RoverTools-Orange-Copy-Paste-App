import React from "react";

/** How far a bulk upload or removal is. A count alone looks frozen on a large
 *  history, so the bar carries the movement and the label the number. */
export const BulkBar: React.FC<{ done: number; total: number; verb: string }> = ({
  done,
  total,
  verb,
}) => (
  <div className="acct-progress">
    <div
      className="acct-track"
      role="progressbar"
      aria-label={verb}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={done}
    >
      <span style={{ width: `${Math.min(100, (done / Math.max(1, total)) * 100)}%` }} />
    </div>
    <span className="acct-value">
      {verb} {done.toLocaleString()} of {total.toLocaleString()}
    </span>
  </div>
);
