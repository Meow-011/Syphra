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
