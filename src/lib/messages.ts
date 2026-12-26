// User-facing Thai text. Rust sends codes and English diagnostics; wording lives here.
import type { ErrorCode } from "./bindings/ErrorCode";
import type { Preset } from "./bindings/Preset";
import type { Stage } from "./bindings/Stage";

export const errorText: Record<ErrorCode, { title: string; hint?: string }> = {
  invalidUrl: {
    title: "ลิงก์ไม่ถูกต้อง",
    hint: "ตรวจสอบว่าวางลิงก์ครบ และเป็นลิงก์เว็บ (http หรือ https) เพียงลิงก์เดียว",
  },
  unsupportedUrl: {
    title: "ยังไม่รองรับลิงก์นี้",
    hint: "ลองใช้ลิงก์ของหน้าวิดีโอโดยตรง หรืออัปเดต yt-dlp",
  },
  dependencyMissing: { title: "ไม่พบ yt-dlp", hint: "ติดตั้งเครื่องมือก่อน ดูวิธีได้ที่แถบด้านบน" },
  ffmpegMissing: {
    title: "ไม่พบ FFmpeg",
    hint: "จำเป็นสำหรับรวมภาพกับเสียงและแปลงไฟล์เสียง ดูวิธีติดตั้งที่แถบด้านบน",
  },
  unavailable: { title: "วิดีโอนี้ไม่พร้อมใช้งาน", hint: "อาจถูกลบ ถูกตั้งเป็นส่วนตัว หรือลิงก์ผิด" },
  ageRestricted: {
    title: "วิดีโอนี้จำกัดอายุ",
    hint: "ต้องลงชื่อเข้าใช้ก่อน การใช้คุกกี้ของเบราว์เซอร์จะมาในเวอร์ชันถัดไป",
  },
  membersOnly: { title: "วิดีโอนี้สำหรับสมาชิกช่องเท่านั้น" },
  geoBlocked: { title: "วิดีโอนี้ไม่เปิดให้ดูในประเทศของคุณ" },
  botCheck: {
    title: "เว็บไซต์ขอให้ยืนยันว่าไม่ใช่บอท",
    hint: "รอสักครู่แล้วลองใหม่ ถ้ายังไม่ได้ อาจต้องใช้คุกกี้ของเบราว์เซอร์ (มาในเวอร์ชันถัดไป)",
  },
  liveNotSupported: { title: "ยังไม่รองรับไลฟ์ หรือรอบพรีเมียร์ที่ยังไม่เริ่ม" },
  playlistNotSupported: {
    title: "ยังไม่รองรับเพลย์ลิสต์",
    hint: "เปิดคลิปที่ต้องการแล้วคัดลอกลิงก์ของคลิปนั้นมาแทน",
  },
  forbidden: {
    title: "เซิร์ฟเวอร์ไม่อนุญาตให้ดาวน์โหลด (403)",
    hint: "ลองใหม่อีกครั้ง ถ้ายังไม่ได้ให้อัปเดต yt-dlp",
  },
  formatUnavailable: { title: "ไม่มีไฟล์ในรูปแบบที่เลือก", hint: "ลองเลือกรูปแบบอื่น" },
  network: { title: "เชื่อมต่อเครือข่ายไม่ได้", hint: "ตรวจสอบอินเทอร์เน็ตแล้วลองใหม่" },
  diskFull: { title: "พื้นที่ดิสก์ไม่พอ", hint: "ลบไฟล์ที่ไม่ใช้ หรือเปลี่ยนโฟลเดอร์ปลายทาง" },
  fileSystem: { title: "อ่านหรือเขียนไฟล์ไม่ได้", hint: "ตรวจสอบโฟลเดอร์ปลายทางและสิทธิ์การเขียน" },
  timeout: { title: "รอนานเกินไป", hint: "ลองใหม่อีกครั้ง" },
  cancelled: { title: "ยกเลิกแล้ว" },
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

/** yt-dlp postprocessor names → what they do. */
export function postprocessorText(name: string | null): string | null {
  if (!name) return null;
  if (name === "Merger") return "รวมภาพกับเสียง";
  if (name === "ExtractAudio") return "แปลงไฟล์เสียง";
  if (name === "MoveFiles") return "ย้ายไฟล์";
  if (name.startsWith("Fixup")) return "ซ่อมแซมไฟล์";
  if (name.startsWith("Embed")) return "ฝังข้อมูล";
  return name;
}

export interface PresetOption {
  id: Preset;
  title: string;
  detail: string;
  audio: boolean;
}

export const presetOptions: PresetOption[] = [
  {
    id: "compatible",
    title: "วิดีโอ MP4",
    detail: "เล่นได้ทุกเครื่อง · H.264 สูงสุด 1080p",
    audio: false,
  },
  {
    id: "best",
    title: "วิดีโอคุณภาพสูงสุด",
    detail: "MKV · ความละเอียดสูงสุดที่มี (4K ขึ้นไป)",
    audio: false,
  },
  {
    id: "audioOriginal",
    title: "เสียงต้นฉบับ",
    detail: "M4A หรือ Opus · ไม่แปลง ไม่เสียคุณภาพ",
    audio: true,
  },
  { id: "mp3", title: "เสียง MP3", detail: "แปลงเป็น MP3 คุณภาพสูง", audio: true },
];

export function presetTitle(id: Preset): string {
  return presetOptions.find((p) => p.id === id)?.title ?? id;
}
