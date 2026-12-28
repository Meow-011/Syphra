const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return "–";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toFixed(digits)} ${UNITS[unit]}`;
}

export function formatSpeed(bytesPerSecond: number | null | undefined): string {
  return bytesPerSecond ? `${formatBytes(bytesPerSecond)}/s` : "–";
}

/** 75 → "1:15", 3725 → "1:02:05". */
export function formatClock(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) return "–";
  const total = Math.round(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return `${h > 0 ? `${h}:` : ""}${mm}:${String(s).padStart(2, "0")}`;
}

/** Like formatClock, keeping tenths when present: 83.5 → "1:23.5". */
export function formatClockPrecise(seconds: number): string {
  const whole = Math.floor(seconds);
  const tenths = Math.round((seconds - whole) * 10);
  if (tenths === 0 || tenths === 10) return formatClock(Math.round(seconds));
  return `${formatClock(whole)}.${tenths}`;
}

/** "90", "1:30", "1:02:03", "1:23.5" → seconds; null when not a time. */
export function parseClock(text: string): number | null {
  const trimmed = text.trim();
  if (!/^\d+(:\d{1,2}){0,2}(\.\d+)?$/.test(trimmed)) return null;
  const parts = trimmed.split(":");
  const seconds = parts.reduce((total, part) => total * 60 + Number(part), 0);
  // Minutes and seconds past the first field must be below 60.
  if (parts.slice(1).some((p) => Number(p) >= 60)) return null;
  return Number.isFinite(seconds) ? seconds : null;
}

const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const whole = new Intl.NumberFormat("en");

/** 1234567 → "1.2M". */
export function formatCompact(count: number): string {
  return compact.format(count);
}

/** 1234567 → "1,234,567". */
export function formatCount(count: number): string {
  return whole.format(count);
}

/** 2 → "2nd", 11 → "11th", 21 → "21st". */
export function formatOrdinal(n: number): string {
  const tens = n % 100;
  const suffix = tens >= 11 && tens <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th");
  return `${n}${suffix}`;
}

// A calendar day, the same everywhere: "12 Mar 2013".
const day = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });

/** "2013-03-12" → "12 Mar 2013". */
export function formatDay(iso: string): string {
  const date = new Date(`${iso}T00:00:00Z`);
  return Number.isNaN(date.getTime()) ? iso : day.format(date);
}

/** Kbit/s → "2.6 Mbit/s" or "129 kbit/s". */
export function formatBitrate(kbps: number): string {
  return kbps >= 1000 ? `${(kbps / 1000).toFixed(1)} Mbit/s` : `${Math.round(kbps)} kbit/s`;
}

/** 44100 → "44.1 kHz". */
export function formatSampleRate(hz: number): string {
  return `${Number((hz / 1000).toFixed(1))} kHz`;
}

/** 29.97 → "30 fps". */
export function formatFps(fps: number): string {
  return `${Math.round(fps)} fps`;
}

export function formatPercent(percent: number | null | undefined): string {
  if (percent == null) return "";
  return `${percent >= 99.95 ? 100 : percent.toFixed(1)}%`;
}

const relative = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
// Day before month and a 24-hour clock: "26 Dec 2026, 15:04".
const dateTime = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** "just now", "5 minutes ago", then a date for anything older than a day. */
export function formatWhen(ms: number, now = Date.now()): string {
  const seconds = Math.round((ms - now) / 1000);
  if (Math.abs(seconds) < 45) return "just now";
  const minutes = Math.round(seconds / 60);
  if (Math.abs(minutes) < 60) return relative.format(minutes, "minute");
  const hours = Math.round(minutes / 60);
  if (Math.abs(hours) < 24) return relative.format(hours, "hour");
  return dateTime.format(ms);
}

export function formatDateTime(ms: number): string {
  return dateTime.format(ms);
}

/** When a stream that hasn't started is due: "Starts in 5 minutes", "Starts in
 *  2 hours", "Starts 26 Dec 2026, 15:04"; "Starts any moment" once it's time. */
export function formatStartsAt(ms: number, now = Date.now()): string {
  if (ms - now < 45_000) return "Starts any moment";
  const minutes = Math.round((ms - now) / 60_000);
  if (minutes < 60) return `Starts ${relative.format(minutes, "minute")}`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `Starts ${relative.format(hours, "hour")}`;
  return `Starts ${dateTime.format(ms)}`;
}

/** "2021-11-05" → "5 years ago", "3 months ago", "yesterday"; null for a future or bad date. */
export function formatAge(iso: string, now = Date.now()): string | null {
  const then = Date.parse(`${iso}T00:00:00Z`);
  if (Number.isNaN(then)) return null;
  const days = Math.floor((now - then) / 86_400_000);
  if (days < 0) return null;
  if (days < 1) return "today";
  if (days < 30) return relative.format(-days, "day");
  const months = Math.floor(days / 30.44);
  if (months < 12) return relative.format(-months, "month");
  return relative.format(-Math.floor(days / 365.25), "year");
}
