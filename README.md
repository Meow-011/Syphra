# Syphra

แอปเดสก์ท็อปสำหรับดาวน์โหลดวิดีโอและเสียงจาก YouTube และเว็บไซต์อื่นที่ [yt-dlp](https://github.com/yt-dlp/yt-dlp) รองรับ
สร้างด้วย Rust + Tauri 2 + Svelte 5

> ใช้กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น เช่น ผลงานของคุณเอง หรือเนื้อหาที่เจ้าของอนุญาต

## สถานะ

ขั้นที่ 0 (walking skeleton) ใช้งานได้แล้ว: วางลิงก์ → ดึงข้อมูล (ชื่อ, ภาพปก, ความยาว) → เลือกรูปแบบ → ดาวน์โหลดพร้อม % / ความเร็ว / เวลาที่เหลือ → ยกเลิก / ลองใหม่ → แสดงไฟล์ในโฟลเดอร์

## โครงสร้าง

```
crates/syphra-core/     แกนหลัก ไม่ผูกกับ UI
  src/ytdlp/args.rs       สร้าง command line ของ yt-dlp (argv เท่านั้น ไม่ผ่าน shell)
  src/ytdlp/progress.rs   อ่านบรรทัด progress แล้วรวมเป็นเปอร์เซ็นต์เดียว (ภาพ + เสียง)
  src/ytdlp/errors.rs     แปลง error ของ yt-dlp เป็นรหัสที่ UI อธิบายเป็นภาษาคนได้
  src/ytdlp/metadata.rs   อ่านผล `yt-dlp -J`
  src/job.rs              รันงานดาวน์โหลดหนึ่งงานตั้งแต่ต้นจนจบ
  src/fsutil.rs           ย้ายไฟล์ไปปลายทาง ตั้งชื่อใหม่เมื่อซ้ำ ลบโฟลเดอร์งาน
  src/deps.rs             หา yt-dlp / FFmpeg / Deno และตรวจเวอร์ชัน
  src/process.rs          รันโปรเซสลูกแบบไม่มีหน้าต่าง console และฆ่าทั้ง process tree ได้
  examples/cli.rs         CLI สำหรับลอง core โดยไม่ต้องเปิด UI
src-tauri/              Tauri shell: commands, state, log
src/                    หน้า UI (Svelte 5)
  lib/bindings/           TypeScript types ที่ generate จาก Rust (ห้ามแก้มือ)
scripts/fetch-deps.ps1  ติดตั้ง yt-dlp / FFmpeg / Deno สำหรับ dev บน Windows
```

## เริ่มพัฒนา (Windows)

ต้องมี Rust stable (1.92 ขึ้นไป), Node.js 22 ขึ้นไป และ WebView2 (มีอยู่แล้วใน Windows 11)

```powershell
npm install
powershell -ExecutionPolicy Bypass -File scripts\fetch-deps.ps1   # ครั้งแรกครั้งเดียว
npm run tauri dev
```

`fetch-deps.ps1` ดาวน์โหลด build ทางการจาก GitHub ตรวจ SHA-256 ทุกไฟล์ แล้วติดตั้งไว้ใน
`%LOCALAPPDATA%\com.syphra.desktop\bin` เท่านั้น ไม่แตะ PATH หรือระบบ (ใช้ชั่วคราวจนกว่าตัวจัดการเครื่องมือในแอปจะเสร็จ)

| คำสั่ง | ทำอะไร |
| --- | --- |
| `npm run tauri dev` | เปิดแอปโหมดพัฒนา (แก้ UI แล้วรีโหลดเอง) |
| `cargo test -p syphra-core` | เทส core และ generate TS bindings ใหม่ |
| `npm run check` | type-check หน้า UI |
| `npx tauri build` | build ตัวติดตั้งของ OS ที่ใช้อยู่ |
| `cargo run -p syphra-core --example cli -- info <url>` | ลองดึงข้อมูลผ่าน CLI |
| `cargo run -p syphra-core --example cli -- download <url> --preset mp3` | ลองดาวน์โหลดผ่าน CLI |

### โปรเจกต์อยู่ใน OneDrive

`.cargo/config.toml` (เฉพาะเครื่องนี้ ไม่ commit) ย้ายโฟลเดอร์ build ของ Rust ไปไว้ที่
`%LOCALAPPDATA%\syphra-dev\target` เพื่อไม่ให้ OneDrive sync ไฟล์หลาย GB และล็อกไฟล์ระหว่าง build
ถ้า clone ไปเครื่องอื่นที่อยู่ใน OneDrive ให้สร้างไฟล์นี้ใหม่:

```toml
[build]
target-dir = "C:/Users/<ชื่อผู้ใช้>/AppData/Local/syphra-dev/target"
```

## ข้อมูลของแอป

ทั้งหมดอยู่ใน `%LOCALAPPDATA%\com.syphra.desktop\`

- `bin\` yt-dlp, FFmpeg และ Deno ของ Syphra เอง (หาที่นี่ก่อน แล้วจึงหาใน PATH)
- `jobs\` โฟลเดอร์ชั่วคราวของแต่ละงาน ลบเองเมื่อจบหรือยกเลิก ถ้าแอปปิดผิดปกติ จะลบตอนเปิดแอปครั้งถัดไป
- `logs\` log รายวัน เก็บ 7 วัน ไม่มี cookie รหัสผ่าน หรือ proxy credential

## หลักการออกแบบ

- **ไม่บล็อก UI**: ทุก command เป็น async งานดาวน์โหลดและการอ่าน log ของ yt-dlp อยู่ใน background task
- **ไฟล์ชั่วคราวแยกจากปลายทาง**: yt-dlp เขียนเฉพาะใน `jobs\<id>\` เสร็จแล้ว Syphra จึงย้ายไฟล์ไปโฟลเดอร์ปลายทาง
  ถ้าชื่อซ้ำจะตั้งเป็น `ชื่อ (1).mp4` ไม่เขียนทับไฟล์เดิม
- **ยกเลิกแล้วไม่มีอะไรค้าง**: โปรเซส yt-dlp / FFmpeg อยู่ใน Job Object ยกเลิกหรือแอปถูกปิดกลางคัน โปรเซสลูกจะถูกปิดตามทั้งหมด
- **ปลอดภัยกับ input**: เรียก yt-dlp ด้วย argv เสมอ ใส่ `--ignore-config` ทุกครั้ง URL อยู่หลัง `--`
  และไม่รับ URL ที่ขึ้นต้นด้วย `-` (กัน argument injection เช่น `--exec`)
- **ขอข้อมูลจากเว็บให้น้อย**: ข้อมูลที่ดึงตอนกด "ดึงข้อมูล" ถูกใช้ต่อตอนดาวน์โหลด (`--load-info-json`)
  ลดคำขอไป YouTube ลงครึ่งหนึ่ง ซึ่งช่วยเรื่องหน้า "ยืนยันว่าไม่ใช่บอท" และเริ่มดาวน์โหลดได้เร็วขึ้น
- **สิทธิ์ของหน้าเว็บน้อยที่สุด**: webview ได้แค่ `core:default` ส่วนหน้าต่างเลือกโฟลเดอร์และการเปิดโฟลเดอร์ทำจากฝั่ง Rust
- ดาวน์โหลดพร้อมกันได้ 2 งาน ที่เหลือรอคิว

## Roadmap

1. SQLite: ประวัติ และคิวที่ยังอยู่หลังปิดแอป, Pause / Retry อัตโนมัติ
2. ตัวจัดการเครื่องมือในแอป: ติดตั้งและอัปเดต yt-dlp / FFmpeg / Deno เอง พร้อมตรวจ SHA-256
3. Cookies (จากเบราว์เซอร์หรือไฟล์) และ proxy แบบระบุเอง สำหรับเคสที่จำเป็น
4. Phase 2: เลือกคลิปจากเพลย์ลิสต์, ตัดช่วงเวลา, ฝังซับ / metadata / ภาพปก, ค้นหาประวัติ
5. CI build แยก Windows / macOS / Linux
