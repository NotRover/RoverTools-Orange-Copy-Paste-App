import { sharedNow } from "../../../clock";

/** How long is left to answer an invite. The server refuses one past its time,
 *  so that is said before the user presses Accept on it. */
export function inviteExpiry(ms: number): string {
  const mins = Math.round((ms - sharedNow()) / 60000);
  if (mins <= 0) return "Expired";
  if (mins < 60) return `Expires in ${mins} min`;
  const hours = Math.round(mins / 60);
  if (hours < 48) return `Expires in ${hours} hr`;
  return `Expires in ${Math.round(hours / 24)} days`;
}
