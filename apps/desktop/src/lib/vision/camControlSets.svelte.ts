// What both camera-control pages (Board > Cameras and the pipeline page's camera settings) do the same way with
// Styx's controls, so they cannot drift apart: the span a control takes, a flag listed for a choice, and what a
// control shows when a set fails.
//
// Raze #2, 2026-12-09: exposure offered 9..476067 us while 120 fps allows 9..8099; a set past that hung cam0, five
// sets in a row failed "the camera did not answer" while the slider stayed on the value sent, and flicker was sent
// as "false".

/** The span a ranged control takes: the one its camera's current mode allows (`effective`), else the sensor's whole
 *  `range`, else the bounds in `range_text`. Both undefined when the board reports none: the page says so. */
export function controlSpan(
  c: { effective?: unknown; range?: { min?: unknown; max?: unknown } | null },
  fromText: { min?: number; max?: number },
): { min?: number; max?: number } {
  const finite = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);
  if (Array.isArray(c.effective) && c.effective.length === 2 && c.effective.every(finite)) {
    return { min: c.effective[0], max: c.effective[1] };
  }
  return {
    min: finite(c.range?.min) ? c.range.min : fromText.min,
    max: finite(c.range?.max) ? c.range.max : fromText.max,
  };
}

/** A choice control that Styx lists with a flag value (Raze #2's `flicker`: `{kind: flag, value: false}`, choices
 *  off|50|60|auto) holds the choice the flag stands for: false is `off`, true is `on` (else `auto`). The page shows
 *  and sends that word, never "false". */
export function flagAsOption(options: string[], v: unknown): unknown {
  if (typeof v !== "boolean") return v;
  const pick = (word: string) => options.find((o) => o.toLowerCase() === word);
  return (v ? (pick("on") ?? pick("auto")) : pick("off")) ?? v;
}

/** What the camera confirmed; `value` is undefined when the board reported none (the page shows "—"). */
export type Confirmed = { value: number | boolean | string | undefined; auto: boolean };

/**
 * One page's camera-control sets: what the camera last confirmed for each control (a name, or `dev:<id>` for a
 * device control), the newest set of each (only its answer changes what the control shows, so a quick run of
 * changes ends on the last one), and each control's last failure, shown on the control.
 */
export class CamSets {
  faults = $state<Record<string, string>>({});
  /** Sets sent and not yet answered (the page shows it as `data-cam-sets-pending`, which tests wait on). */
  pending = $state(0);
  #confirmed = new Map<string, Confirmed>();
  #seq = new Map<string, number>();

  /** A fresh listing: everything it says is confirmed, and old failures go. */
  reset(entries: Iterable<[string, Confirmed]>) {
    this.#confirmed = new Map(entries);
    this.faults = {};
  }

  confirm(key: string, held: Confirmed) {
    this.#confirmed.set(key, held);
  }

  confirmed(key: string): Confirmed | undefined {
    return this.#confirmed.get(key);
  }

  /** Starts a set of `key` (call [`end`] when it is answered); the answer is whether it is still the newest. */
  begin(key: string): () => boolean {
    this.pending += 1;
    const seq = (this.#seq.get(key) ?? 0) + 1;
    this.#seq.set(key, seq);
    return () => this.#seq.get(key) === seq;
  }

  end() {
    this.pending = Math.max(0, this.pending - 1);
  }

  say(key: string, text: string | null) {
    if (text === null) {
      if (key in this.faults) {
        const { [key]: _gone, ...rest } = this.faults;
        this.faults = rest;
      }
    } else {
      this.faults = { ...this.faults, [key]: text };
    }
  }

  /** A set that failed: the words for the control, saying what it shows again. */
  failed(key: string, label: string, e: unknown): Confirmed | undefined {
    const was = this.#confirmed.get(key);
    const why = e instanceof Error ? e.message : String(e);
    const shown = was?.auto ? "Auto" : was?.value === undefined ? undefined : String(was.value);
    this.say(key, `${label}: ${why}${shown !== undefined ? ` (showing ${shown}, what the camera last confirmed)` : ""}`);
    return was;
  }
}
