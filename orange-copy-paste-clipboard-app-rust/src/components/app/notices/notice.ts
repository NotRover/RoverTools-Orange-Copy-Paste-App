import { sharedNow } from "../../../clock";
import type { AppNotification } from "../../../types";

/** Whether the server wrote this row, so it can be opened as a notice. */
export const isNotice = (n: AppNotification) => n.id.startsWith("announcement:");

/** The newest notice at `level` that is unread and has not ended. */
export const waitingNotice = (items: AppNotification[], level: "important" | "critical") =>
  items.find(
    (n) =>
      isNotice(n) &&
      !n.read &&
      n.data.level === level &&
      !(Number(n.data.expires_at) <= sharedNow()),
  );
