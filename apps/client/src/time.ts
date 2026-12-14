const RELATIVE = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const STEPS: [Intl.RelativeTimeFormatUnit, number][] = [["second", 60], ["minute", 60], ["hour", 24], ["day", 365]];

/** "5 minutes ago" / "in 2 hours", from a Unix time in seconds. */
export function relative(seconds: number, now = Date.now() / 1000): string {
  let value = seconds - now;
  for (const [unit, size] of STEPS) {
    if (Math.abs(value) < size) return RELATIVE.format(Math.round(value), unit);
    value /= size;
  }
  return RELATIVE.format(Math.round(value), "year");
}

/** Date and time on this device's clock, with its time zone and how long ago it was. */
export function when(seconds: number): string {
  // dateStyle/timeStyle cannot be combined with timeZoneName: list the fields instead.
  const text = new Date(seconds * 1000).toLocaleString([], { year: "numeric", month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit", timeZoneName: "short" });
  return `${text} (${relative(seconds)})`;
}

/** Time of day on this device's clock, with its time zone. */
export function clock(seconds: number): string {
  return new Date(seconds * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit", timeZoneName: "short" });
}
