/**
 * How a camera control's value is shown, from the unit Styx declares for it (styx `crates/core/controls`,
 * `Control::spec`): a milli-scaled plain number is shown divided by 1000 with the unit it means, never the word
 * "milli". Gain is "milli", thousandths of unity gain (styx `native-controls` error.rs): 1000 is 1.0×. Gamma is
 * "milli-gamma": 2200 is a gamma of 2.2. Frame rate is "mHz": 30000 is 30 Hz. The camera is always sent and read
 * in its own unit; only what is shown is scaled.
 */
export function camShown(unit: string): { scale: number; unit: string } {
  switch (unit) {
    case "milli":
      return { scale: 1000, unit: "×" };
    case "milli-gamma":
      return { scale: 1000, unit: "" };
    case "mHz":
      return { scale: 1000, unit: "Hz" };
    default:
      return { scale: 1, unit };
  }
}

/** A value in the camera's own unit as shown: scaled, with the unit it means. Anything not a number as it is. */
export function camText(value: unknown, unit: string): string {
  const shown = camShown(unit);
  const text =
    typeof value === "number" && Number.isFinite(value)
      ? shown.scale === 1
        ? String(value)
        : String(Number((value / shown.scale).toFixed(3)))
      : String(value);
  return shown.unit === "×" ? `${text}×` : shown.unit ? `${text} ${shown.unit}` : text;
}
