// When the app tells the person that the core cannot be reached. A short gap in the link is not a loss: the
// banner is held back for one full retry cycle, and only a link that stays unreachable past it is shown.
// A pure module (no imports), so the unit-style specs can test the decision without the app running.

/** The failure rule's retry cap: the transports wait at most this long between tries. A gap that the retries
 *  have not cleared within one cap is a real loss; a shorter one is a blip the next try already answered. */
export const RETRY_CAP_MS = 5000;

export type LinkLoss = { reason: string; since: number };

/** What to show for a link loss, `""` for none. A link that has never connected shows its reason at once (a
 *  board that never connected must still say so); one that was connected is shown only after `RETRY_CAP_MS`. */
export function shownLoss(loss: LinkLoss | null, now: number, everConnected: boolean): string {
  if (!loss) return "";
  if (!everConnected) return loss.reason;
  return now - loss.since >= RETRY_CAP_MS ? loss.reason : "";
}

/** Milliseconds until a held loss would be shown (0 when it is shown or there is none). */
export function holdLeft(loss: LinkLoss | null, now: number, everConnected: boolean): number {
  if (!loss || !everConnected) return 0;
  return Math.max(0, RETRY_CAP_MS - (now - loss.since));
}
