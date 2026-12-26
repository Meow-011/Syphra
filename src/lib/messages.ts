// User-facing Thai text. Rust sends codes and English diagnostics; wording lives here.
import type { Browser } from "./bindings/Browser";
import type { CookieMode } from "./bindings/CookieMode";
import type { ErrorCode } from "./bindings/ErrorCode";
import type { JobStatus } from "./bindings/JobStatus";
import type { Preset } from "./bindings/Preset";
import type { Stage } from "./bindings/Stage";
import type { StatusFilter } from "./bindings/StatusFilter";
import type { Tool } from "./bindings/Tool";

const COOKIE_HINT = "เปิดใช้คุกกี้ของเบราว์เซอร์ที่ลงชื่อเข้าใช้ไว้ได้ที่ การตั้งค่า › เครือข่าย";

export const errorText: Record<ErrorCode, { title: string; hint?: string }> = {
  invalidUrl: {
    title: "ลิงก์ไม่ถูกต้อง",
    hint: "ตรวจสอบว่าวางลิงก์ครบ และเป็นลิงก์เว็บ (http หรือ https) เพียงลิงก์เดียว",
  },
  invalidOptions: {
    title: "ตัวเลือกไม่ถูกต้อง",
    hint: "ตรวจสอบช่วงเวลา ความละเอียด รหัสภาษา หรือที่อยู่พร็อกซี",
  },
  unsupportedUrl: {
    title: "ยังไม่รองรับลิงก์นี้",
    hint: "ลองใช้ลิงก์ของหน้าวิดีโอโดยตรง หรืออัปเดต yt-dlp",
  },
  dependencyMissing: {
    title: "ไม่พบ yt-dlp",
    hint: "ติดตั้งได้จากแถบแจ้งเตือนด้านบน หรือที่ การตั้งค่า › เครื่องมือ",
  },
  ffmpegMissing: {
    title: "ไม่พบ FFmpeg",
    hint: "จำเป็นสำหรับรวมภาพกับเสียง แปลงไฟล์ และฝังข้อมูล ติดตั้งได้ที่ การตั้งค่า › เครื่องมือ",
  },
  unavailable: { title: "วิดีโอนี้ไม่พร้อมใช้งาน", hint: "อาจถูกลบ ถูกตั้งเป็นส่วนตัว หรือลิงก์ผิด" },
  ageRestricted: { title: "วิดีโอนี้จำกัดอายุ ต้องลงชื่อเข้าใช้", hint: COOKIE_HINT },
  membersOnly: {
    title: "วิดีโอนี้สำหรับสมาชิกช่องเท่านั้น",
    hint: "ต้องใช้คุกกี้ของบัญชีที่เป็นสมาชิก ตั้งค่าได้ที่ การตั้งค่า › เครือข่าย",
  },
  loginRequired: { title: "ต้องลงชื่อเข้าใช้ก่อน", hint: COOKIE_HINT },
  geoBlocked: { title: "วิดีโอนี้ไม่เปิดให้ดูในประเทศของคุณ" },
  botCheck: {
    title: "เว็บไซต์ขอให้ยืนยันว่าไม่ใช่บอท",
    hint: `รอสักครู่แล้วลองใหม่ ถ้ายังไม่ได้ ${COOKIE_HINT}`,
  },
  cookiesUnavailable: {
    title: "อ่านคุกกี้ของเบราว์เซอร์ไม่ได้",
    hint: "ปิดเบราว์เซอร์ก่อนแล้วลองใหม่ หรือเปลี่ยนไปใช้ Firefox หรือไฟล์ cookies.txt (Chrome และ Edge รุ่นใหม่บน Windows เข้ารหัสคุกกี้แบบที่ yt-dlp อ่านไม่ได้)",
  },
  proxy: {
    title: "เชื่อมต่อผ่านพร็อกซีไม่ได้",
    hint: "ตรวจสอบที่อยู่พร็อกซีที่ การตั้งค่า › เครือข่าย หรือลบออกถ้าไม่ได้ใช้",
  },
  liveNotSupported: { title: "ยังไม่รองรับไลฟ์ หรือรอบพรีเมียร์ที่ยังไม่เริ่ม" },
  forbidden: {
    title: "เซิร์ฟเวอร์ไม่อนุญาตให้ดาวน์โหลด (403)",
    hint: "ลองใหม่อีกครั้ง ถ้ายังไม่ได้ให้อัปเดต yt-dlp",
  },
  formatUnavailable: {
    title: "ไม่มีไฟล์ในรูปแบบที่เลือก",
    hint: "ลองเลือกรูปแบบหรือความละเอียดอื่น",
  },
  network: { title: "เชื่อมต่อเครือข่ายไม่ได้", hint: "ตรวจสอบอินเทอร์เน็ตแล้วลองใหม่" },
  diskFull: { title: "พื้นที่ดิสก์ไม่พอ", hint: "ลบไฟล์ที่ไม่ใช้ หรือเปลี่ยนโฟลเดอร์ปลายทาง" },
  fileSystem: { title: "อ่านหรือเขียนไฟล์ไม่ได้", hint: "ตรวจสอบโฟลเดอร์ปลายทางและสิทธิ์การเขียน" },
  storage: {
    title: "บันทึกประวัติไม่ได้",
    hint: "ฐานข้อมูลของแอปมีปัญหา ลองปิดแล้วเปิดแอปใหม่",
  },
  timeout: { title: "รอนานเกินไป", hint: "ลองใหม่อีกครั้ง" },
  cancelled: { title: "ยกเลิกแล้ว" },
  invalidState: { title: "ทำรายการนี้ไม่ได้ในสถานะปัจจุบัน", hint: "รายการอาจเปลี่ยนสถานะไปแล้ว" },
  busy: {
    title: "เครื่องมือกำลังถูกใช้งานอยู่",
    hint: "หยุดการดาวน์โหลดชั่วคราว หรือรอให้เสร็จก่อน แล้วลองใหม่",
  },
  checksumMismatch: {
    title: "ไฟล์ที่ดาวน์โหลดไม่ผ่านการตรวจสอบ SHA-256",
    hint: "Syphra ไม่ได้ติดตั้งไฟล์นี้ ลองใหม่ภายหลัง",
  },
  unsupportedPlatform: {
    title: "ไม่มีเวอร์ชันสำหรับระบบนี้",
    hint: "ติดตั้งเองด้วยตัวจัดการแพ็กเกจของระบบ แล้วกดตรวจสอบอีกครั้ง",
  },
  unknown: { title: "เกิดข้อผิดพลาด", hint: "ลองใหม่ หรืออัปเดต yt-dlp ดูรายละเอียดด้านล่าง" },
};

export const stageText: Record<Stage, string> = {
  queued: "รอคิว",
  preparing: "กำลังเตรียม",
  downloadingVideo: "กำลังดาวน์โหลดภาพ",
  downloadingAudio: "กำลังดาวน์โหลดเสียง",
  downloading: "กำลังดาวน์โหลด",
  processing: "กำลังประมวลผล",
  finalizing: "กำลังย้ายไฟล์ไปยังโฟลเดอร์",
};

export const statusText: Record<JobStatus, string> = {
  queued: "รอคิว",
  running: "กำลังดาวน์โหลด",
  paused: "หยุดชั่วคราว",
  completed: "เสร็จแล้ว",
  failed: "ไม่สำเร็จ",
  cancelled: "ยกเลิกแล้ว",
};

export const filterText: Record<StatusFilter, string> = {
  all: "ทั้งหมด",
  active: "กำลังโหลด",
  completed: "เสร็จแล้ว",
  failed: "ไม่สำเร็จ",
  cancelled: "ยกเลิกแล้ว",
};

/** yt-dlp extractor keys whose display name differs from the key. */
const SITE_NAMES: Record<string, string> = {
  Youtube: "YouTube",
  YoutubeTab: "YouTube",
  YoutubeClip: "YouTube",
  ArchiveOrg: "Internet Archive",
  BiliBili: "Bilibili",
  Soundcloud: "SoundCloud",
  SoundcloudSet: "SoundCloud",
  TikTok: "TikTok",
  Twitter: "X (Twitter)",
  TwitchVod: "Twitch",
  TwitchClips: "Twitch",
  Vimeo: "Vimeo",
  Dailymotion: "Dailymotion",
  PeerTube: "PeerTube",
  Niconico: "Niconico",
  Reddit: "Reddit",
  Facebook: "Facebook",
  Instagram: "Instagram",
};

/** "Youtube" → "YouTube"; a direct file link → its host name. */
export function siteName(extractor: string, pageUrl: string): string {
  if (extractor === "Generic" || extractor === "") {
    try {
      return new URL(pageUrl).hostname.replace(/^www\./, "");
    } catch {
      return "ลิงก์โดยตรง";
    }
  }
  return SITE_NAMES[extractor] ?? extractor;
}

/** A link as a short line: host and path, no scheme. */
export function shortLink(link: string): string {
  try {
    const u = new URL(link);
    return `${u.hostname.replace(/^www\./, "")}${u.pathname === "/" ? "" : u.pathname}${u.search}`;
  } catch {
    return link;
  }
}

/** yt-dlp postprocessor names → what they do. */
export function postprocessorText(name: string | null): string | null {
  if (!name) return null;
  if (name === "Merger") return "รวมภาพกับเสียง";
  if (name === "ExtractAudio") return "แปลงไฟล์เสียง";
  if (name === "MoveFiles") return "ย้ายไฟล์";
  if (name === "FFmpegMetadata" || name === "Metadata") return "ฝังข้อมูลวิดีโอ";
  if (name === "EmbedThumbnail") return "ฝังภาพปก";
  if (name === "EmbedSubtitle") return "ฝังคำบรรยาย";
  if (name.startsWith("Fixup")) return "ซ่อมแซมไฟล์";
  if (name.startsWith("Embed")) return "ฝังข้อมูล";
  if (name.includes("Convertor") || name.includes("Converter")) return "แปลงไฟล์";
  return name;
}

export interface PresetOption {
  id: Preset;
  /** Full name, used in the queue. */
  title: string;
  /** Segment label in the format picker. */
  short: string;
  detail: string;
  audio: boolean;
}

export const presetOptions: PresetOption[] = [
  {
    id: "compatible",
    title: "วิดีโอ MP4",
    short: "วิดีโอ MP4",
    detail: "เล่นได้ทุกเครื่อง ทุกโปรแกรม · H.264 + AAC สูงสุด 1080p",
    audio: false,
  },
  {
    id: "best",
    title: "วิดีโอคุณภาพสูงสุด",
    short: "คุณภาพสูงสุด",
    detail: "ไฟล์ MKV · ความละเอียดสูงสุดที่มี ถึง 4K หรือ 8K (AV1 หรือ VP9)",
    audio: false,
  },
  {
    id: "audioOriginal",
    title: "เสียงต้นฉบับ",
    short: "เสียงต้นฉบับ",
    detail: "M4A หรือ Opus · เก็บเสียงตามต้นฉบับ ไม่แปลง ไม่เสียคุณภาพ",
    audio: true,
  },
  {
    id: "mp3",
    title: "เสียง MP3",
    short: "MP3",
    detail: "แปลงเป็น MP3 คุณภาพสูง (VBR) เปิดได้กับทุกเครื่องเล่น",
    audio: true,
  },
];

export function presetTitle(id: Preset): string {
  return presetOptions.find((p) => p.id === id)?.title ?? id;
}

/** The format in a queue row: "MP4 · 1080p". */
export const presetTag: Record<Preset, string> = {
  compatible: "MP4",
  best: "คุณภาพสูงสุด",
  audioOriginal: "เสียงต้นฉบับ",
  mp3: "MP3",
};

export function isAudioPreset(id: Preset): boolean {
  return presetOptions.find((p) => p.id === id)?.audio ?? false;
}

/** The compatible preset never goes above this (H.264 at higher sizes is rare). */
export const COMPATIBLE_MAX_HEIGHT = 1080;
export const HEIGHT_CHOICES = [4320, 2160, 1440, 1080, 720, 480, 360];

export function heightText(height: number): string {
  if (height >= 4320) return `${height}p (8K)`;
  if (height >= 2160) return `${height}p (4K)`;
  if (height >= 1440) return `${height}p (2K)`;
  if (height >= 1080) return `${height}p (Full HD)`;
  if (height >= 720) return `${height}p (HD)`;
  return `${height}p`;
}

/** 2160 → "4K", 1080 → "1080p". */
export function heightShort(height: number): string {
  if (height >= 4320) return "8K";
  if (height >= 2160) return "4K";
  return `${height}p`;
}

export const toolText: Record<Tool, { name: string; role: string }> = {
  ytDlp: { name: "yt-dlp", role: "ตัวดาวน์โหลดหลัก" },
  ffmpeg: { name: "FFmpeg", role: "รวมภาพกับเสียง แปลงไฟล์ และฝังข้อมูล" },
  deno: { name: "Deno", role: "ใช้ถอดรหัสวิดีโอ YouTube (แนะนำ)" },
};

export const cookieModeText: Record<CookieMode, { title: string; detail: string }> = {
  off: { title: "ไม่ใช้คุกกี้", detail: "ค่าเริ่มต้น เหมาะกับคลิปสาธารณะทั่วไป" },
  whenNeeded: {
    title: "ใช้เมื่อจำเป็นเท่านั้น",
    detail: "ลองแบบไม่ใช้ก่อน ใช้คุกกี้เฉพาะเมื่อเว็บขอให้ลงชื่อเข้าใช้ (จำกัดอายุ สมาชิก หรือยืนยันว่าไม่ใช่บอท)",
  },
  always: { title: "ใช้ทุกครั้ง", detail: "ส่งคุกกี้ทุกครั้งที่ดึงข้อมูลและดาวน์โหลด" },
};

export const browserText: Record<Browser, string> = {
  firefox: "Firefox",
  chrome: "Google Chrome",
  edge: "Microsoft Edge",
  brave: "Brave",
  chromium: "Chromium",
  opera: "Opera",
  vivaldi: "Vivaldi",
  safari: "Safari",
  whale: "Naver Whale",
};
