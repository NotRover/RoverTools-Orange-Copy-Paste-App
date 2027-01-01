import React, { useEffect, useRef } from "react";
import { Button } from "../../../design/Button";
import "../../../design/floating.css";
import "./ToastNotification.css";

// Types 
interface ToastAction {
  label: string;
  icon?: React.ReactNode;
  onClick: () => void;
}

interface ToastNotificationProps {
  /** Main message text shown in the toast. */
  message: string;
  /** Optional icon rendered to the left of the message. */
  icon?: React.ReactNode;
  /** Optional action button (e.g. "Undo"). */
  action?: ToastAction;
  /**
   * How long (ms) before the toast auto-dismisses.
   * The action button drains in step with it.
   * Pass 0 to show indefinitely.
   * @default 5000
   */
  duration?: number;
  /** Called once the timer expires. Use to hide the toast from the parent. */
  onDismiss?: () => void;
}

// Component 

const ToastNotification: React.FC<ToastNotificationProps> = ({
  message,
  icon,
  action,
  duration = 5000,
  onDismiss,
}) => {
  // Fire onDismiss after the timer, if one is set.
  //
  // The callback is read through a ref so the timer is armed once per mount.
  // Parents pass an inline closure, which is a new function on every render,
  // and a timer keyed on it restarted each time the app re-rendered - while
  // the timer, a CSS animation on an element that never remounts, kept draining.
  // The toast then outlived its own timer by however long the app stayed busy.
  const onDismissRef = useRef(onDismiss);
  onDismissRef.current = onDismiss;
  useEffect(() => {
    if (!duration) return;
    const id = setTimeout(() => onDismissRef.current?.(), duration);
    return () => clearTimeout(id);
  }, [duration]);

  return (
    <div className="toast ui-float" role="status" aria-live="polite">
      <span className="toast-tile toast-msg">
        {icon && <span className="toast-icon">{icon}</span>}
        <span className="toast-words">{message}</span>
      </span>

      {/* Time matters only while there is something to press, so the button is the timer. */}
      {action && (
        <Button kind="quiet" className="toast-tile toast-action" onClick={action.onClick}>
          {duration > 0 && (
            <span className="toast-timer" style={{ animationDuration: `${duration}ms` }} />
          )}
          {action.icon}
          {action.label}
        </Button>
      )}
    </div>
  );
};

export default ToastNotification;
