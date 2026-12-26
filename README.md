# Syphra

แอปเดสก์ท็อปสำหรับดาวน์โหลดวิดีโอและเสียงจาก YouTube และเว็บไซต์อื่นที่ [yt-dlp](https://github.com/yt-dlp/yt-dlp) รองรับ
สร้างด้วย Rust + Tauri 2 + Svelte 5 ใช้ได้บน Windows, macOS และ Linux

> ใช้กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น เช่น ผลงานของคุณเอง หรือเนื้อหาที่เจ้าของอนุญาต
> โปรดเคารพลิขสิทธิ์และข้อกำหนดการใช้งานของแต่ละเว็บไซต์

## ความสามารถ

- **ดึงข้อมูลก่อนโหลด**: ชื่อ ภาพปก ความยาว ความละเอียดที่มี และภาษาคำบรรยาย โดยไม่บล็อกหน้าจอ
- **รูปแบบไฟล์**: วิดีโอ MP4 (H.264 เล่นได้ทุกเครื่อง), วิดีโอคุณภาพสูงสุด (MKV), เสียงต้นฉบับ (M4A/Opus) หรือ MP3
  พร้อมจำกัดความละเอียดสูงสุด
- **คิวดาวน์โหลด**: พร้อมกัน 1–3 งาน หยุดชั่วคราว / ดาวน์โหลดต่อ (ใช้ไฟล์ที่โหลดไว้แล้วต่อ) / ยกเลิก / ลองใหม่
  แสดง % ความเร็ว และเวลาที่เหลือแบบสด
- **คิวไม่หายเมื่อปิดแอป**: งานที่ค้างจะถูกหยุดชั่วคราวไว้ (หรือดาวน์โหลดต่อเองถ้าเปิดตัวเลือกนี้)
- **ประวัติ**: ค้นหาจากชื่อหรือลิงก์ กรองตามสถานะ ลบทีละรายการหรือล้างที่จบแล้ว (ไม่ลบไฟล์ที่โหลดมา)
- **เพลย์ลิสต์**: เลือกเฉพาะคลิปที่ต้องการ (กด Shift เพื่อเลือกเป็นช่วง) แล้วเข้าคิวทีเดียว
- **ตัดช่วงเวลา**: โหลดเฉพาะช่วงที่เลือก ตัดที่คีย์เฟรม (เร็ว) หรือตัดให้ตรงวินาที (เข้ารหัสใหม่)
- **ฝังข้อมูล**: คำบรรยาย (เลือกภาษา ใช้คำบรรยายอัตโนมัติได้) ข้อมูลวิดีโอ บท และภาพปก
- **ตัวจัดการเครื่องมือในแอป**: ติดตั้งและอัปเดต yt-dlp, FFmpeg และ Deno จาก GitHub ของผู้พัฒนาแต่ละโปรแกรม
  ตรวจ SHA-256 ทุกครั้งก่อนติดตั้ง (บน macOS ติดตั้ง FFmpeg ด้วย `brew install ffmpeg`)
- **คุกกี้และพร็อกซี (เฉพาะเมื่อจำเป็น)**: ใช้คุกกี้จากเบราว์เซอร์หรือไฟล์ `cookies.txt` เฉพาะคลิปที่ต้องลงชื่อเข้าใช้
  หรือใช้ทุกครั้ง และตั้งพร็อกซี http / https / socks ได้ Syphra ไม่เก็บคุกกี้ไว้เองและไม่บันทึกลง log

## ข้อมูลของแอป

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| ข้อมูลแอป | `%LOCALAPPDATA%\com.syphra.desktop\` | `~/Library/Application Support/com.syphra.desktop/` | `~/.local/share/com.syphra.desktop/` |
| log | `%LOCALAPPDATA%\com.syphra.desktop\logs\` | `~/Library/Logs/com.syphra.desktop/` | `~/.local/share/com.syphra.desktop/logs/` |

ในโฟลเดอร์ข้อมูลแอป:

- `syphra.db` ประวัติ คิว และการตั้งค่า (SQLite) ถ้าไฟล์เสีย แอปจะเก็บไฟล์เดิมไว้เป็น `syphra.db.broken-*` แล้วเริ่มใหม่
- `bin/` yt-dlp, FFmpeg และ Deno ที่ Syphra ติดตั้ง (หาที่นี่ก่อน แล้วจึงหาในระบบ) พร้อม `syphra-tools.json` บันทึกเวอร์ชันและ SHA-256
- `jobs/` โฟลเดอร์ชั่วคราวของแต่ละงาน ลบเองเมื่อจบหรือยกเลิก งานที่หยุดชั่วคราวเก็บไฟล์ไว้ใช้ต่อ
  ถ้าแอปปิดผิดปกติ โฟลเดอร์ที่ไม่มีใครใช้จะถูกลบตอนเปิดแอปครั้งถัดไป
- log รายวันเก็บ 7 วัน ไม่มีคุกกี้ รหัสผ่าน หรือรหัสผ่านพร็อกซี

## หลักการออกแบบ

- **ไม่บล็อก UI**: ทุก command เป็น async งานดาวน์โหลดและการอ่าน output ของ yt-dlp อยู่ใน background task เสมอ
- **ฐานข้อมูลเป็นความจริงหนึ่งเดียว**: สถานะงานทุกครั้งที่เปลี่ยนถูกบันทึกก่อนแจ้ง UI หน้าจอรับการเปลี่ยนแปลงสดผ่าน channel เดียว
- **ไฟล์ชั่วคราวแยกจากปลายทาง**: yt-dlp เขียนเฉพาะใน `jobs/<id>/` เสร็จแล้ว Syphra จึงย้ายไฟล์ไปโฟลเดอร์ปลายทาง
  ถ้าชื่อซ้ำจะตั้งเป็น `ชื่อ (1).mp4` ไม่เขียนทับไฟล์เดิม
- **ยกเลิกแล้วไม่มีอะไรค้าง**: โปรเซส yt-dlp / FFmpeg ทั้งหมดอยู่ในกลุ่มเดียว (Job Object บน Windows, process group บน macOS / Linux)
  ยกเลิกหรือปิดแอปกลางคัน โปรเซสลูกจะถูกปิดตามทั้งหมด
- **ไม่ค้างตลอดกาล**: เมื่อ FFmpeg เป็นตัวดาวน์โหลด (ตัดช่วงเวลา) และเซิร์ฟเวอร์หยุดตอบเกิน 30 วินาที งานจะจบด้วย error ที่อ่านเข้าใจได้
  แทนการรอไม่มีที่สิ้นสุด
- **ปลอดภัยกับ input**: เรียก yt-dlp ด้วย argv เสมอ (ไม่ผ่าน shell) ใส่ `--ignore-config` ทุกครั้ง URL อยู่หลัง `--`
  และไม่รับ URL ที่ขึ้นต้นด้วย `-` (กัน argument injection เช่น `--exec`)
- **ขอข้อมูลจากเว็บให้น้อย**: ข้อมูลที่ดึงตอนกด "ดึงข้อมูล" ถูกใช้ต่อตอนดาวน์โหลด (`--load-info-json`)
  ลดคำขอไป YouTube ลงครึ่งหนึ่ง ช่วยเรื่องหน้า "ยืนยันว่าไม่ใช่บอท" และเริ่มดาวน์โหลดได้เร็วขึ้น
- **ฝังภาพปกได้เสมอ**: ไฟล์ที่ฝังภาพปกไม่ได้ (WebM, Ogg, MPEG...) จะถูกย้ายเข้า MKV แบบไม่เข้ารหัสใหม่ก่อนฝัง
- **เครื่องมือปลอดภัย**: ดาวน์โหลดผ่าน HTTPS (rustls) ตรวจ SHA-256 ระหว่างดาวน์โหลดเทียบกับ digest ที่ GitHub เผยแพร่
  (yt-dlp ตรวจกับ `SHA2-256SUMS` ซ้ำอีกชั้น) ติดตั้งแบบสลับโฟลเดอร์ทั้งก้อน ถ้าพลาดกลางทางจะคืนของเดิม
  และไม่อัปเดตระหว่างที่มีงานดาวน์โหลดใช้เครื่องมืออยู่
- **สิทธิ์ของหน้าเว็บน้อยที่สุด**: webview ได้แค่ `core:default` และ CSP เข้มงวด
  ส่วนหน้าต่างเลือกไฟล์ / โฟลเดอร์และการเปิดโฟลเดอร์ทำจากฝั่ง Rust
- **เปิดได้ทีละหน้าต่าง**: เปิดแอปซ้ำจะสลับไปหน้าต่างเดิม (สองหน้าต่างจะแย่งคิวและโฟลเดอร์งานกัน)

## โครงสร้าง

```
crates/syphra-core/       แกนหลัก ไม่ผูกกับ UI
  src/queue.rs              คิว: ช่องดาวน์โหลดพร้อมกัน, pause / resume / cancel / retry, แจ้งการเปลี่ยนแปลงสด
  src/store.rs              SQLite: ประวัติ คิว และการตั้งค่า
  src/job.rs                รันงานดาวน์โหลดหนึ่งงานตั้งแต่ต้นจนจบ
  src/updater.rs            ติดตั้ง / อัปเดตเครื่องมือจาก GitHub พร้อมตรวจ SHA-256
  src/deps.rs               หา yt-dlp / FFmpeg / Deno ตรวจเวอร์ชัน และกันไม่ให้อัปเดตระหว่างใช้งาน
  src/network.rs            คุกกี้และพร็อกซี → argument ของ yt-dlp
  src/options.rs            ตัวเลือกการดาวน์โหลด (ความละเอียด ช่วงเวลา คำบรรยาย การฝังข้อมูล)
  src/preset.rs             รูปแบบไฟล์สำเร็จรูป
  src/settings.rs           การตั้งค่าของแอป
  src/ytdlp/args.rs         สร้าง command line ของ yt-dlp
  src/ytdlp/progress.rs     อ่านบรรทัด progress แล้วรวมเป็นเปอร์เซ็นต์เดียว (ภาพ + เสียง)
  src/ytdlp/errors.rs       แปลง error ของ yt-dlp เป็นรหัสที่ UI อธิบายเป็นภาษาคนได้
  src/ytdlp/metadata.rs     อ่านผล `yt-dlp -J` (วิดีโอและเพลย์ลิสต์)
  src/fsutil.rs             ย้ายไฟล์ไปปลายทาง ตั้งชื่อใหม่เมื่อซ้ำ ลบโฟลเดอร์งาน
  src/process.rs            รันโปรเซสลูกแบบไม่มีหน้าต่าง console และปิดทั้ง process tree ได้
  examples/cli.rs           CLI สำหรับลอง core โดยไม่ต้องเปิด UI
src-tauri/                Tauri shell: commands, state, log
src/                      หน้า UI (Svelte 5)
  lib/*.svelte.ts           store ของการตั้งค่า เครื่องมือ และคิว
  lib/components/           ส่วนประกอบของหน้าจอ
  lib/bindings/             TypeScript types ที่ generate จาก Rust (ห้ามแก้มือ)
scripts/fetch-deps.ps1    ติดตั้งเครื่องมือจาก command line (ทางเลือกของ dev บน Windows)
.github/workflows/        CI และ build ตัวติดตั้งแยกตาม OS
```

## เริ่มพัฒนา

ต้องมี Rust stable (1.92 ขึ้นไป) และ Node.js 22 ขึ้นไป
บน Linux ต้องมีไลบรารีของ Tauri ด้วย เช่นบน Ubuntu:
`sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libssl-dev librsvg2-dev`

```sh
npm install
npm run tauri dev
```

เปิดแอปครั้งแรกจะมีปุ่มติดตั้งเครื่องมือที่ขาดให้กดได้เลย (หรือที่ การตั้งค่า › เครื่องมือ)

| คำสั่ง | ทำอะไร |
| --- | --- |
| `npm run tauri dev` | เปิดแอปโหมดพัฒนา (แก้ UI แล้วรีโหลดเอง) |
| `cargo test -p syphra-core` | เทส core และ generate TS bindings ใหม่ |
| `npm run check` | type-check หน้า UI |
| `cargo clippy --workspace --all-targets -- -D warnings` | lint ฝั่ง Rust (ต้อง `npm run build` ก่อนครั้งแรก) |
| `npx tauri build` | build ตัวติดตั้งของ OS ที่ใช้อยู่ |
| `cargo run -p syphra-core --example cli -- deps` | ดูว่าเจอเครื่องมืออะไรบ้าง |
| `cargo run -p syphra-core --example cli -- updates` | เช็กเวอร์ชันใหม่ของเครื่องมือ |
| `cargo run -p syphra-core --example cli -- install yt-dlp --bin <โฟลเดอร์>` | ลองติดตั้งเครื่องมือ |
| `cargo run -p syphra-core --example cli -- info <url>` | ลองดึงข้อมูล |
| `cargo run -p syphra-core --example cli -- download <url> --preset mp3` | ลองดาวน์โหลด (ตัวเลือกอื่นดูที่หัวไฟล์ `examples/cli.rs`) |

build แบบ debug อ่านตัวแปร `SYPHRA_DATA_DIR` ได้ ใช้แยกข้อมูลทดสอบ (ฐานข้อมูล เครื่องมือ log) ออกจากข้อมูลจริง
build แบบ release ไม่อ่านตัวแปรนี้

```powershell
$env:SYPHRA_DATA_DIR = "$env:TEMP\syphra-test"; npm run tauri dev   # PowerShell
```

```sh
SYPHRA_DATA_DIR=/tmp/syphra-test npm run tauri dev                  # macOS / Linux
```

### โปรเจกต์อยู่ใน OneDrive

`.cargo/config.toml` (เฉพาะเครื่องนี้ ไม่ commit) ย้ายโฟลเดอร์ build ของ Rust ไปไว้ที่
`%LOCALAPPDATA%\syphra-dev\target` เพื่อไม่ให้ OneDrive sync ไฟล์หลาย GB และล็อกไฟล์ระหว่าง build
ถ้า clone ไปเครื่องอื่นที่อยู่ใน OneDrive ให้สร้างไฟล์นี้ใหม่:

```toml
[build]
target-dir = "C:/Users/<ชื่อผู้ใช้>/AppData/Local/syphra-dev/target"
```

## CI และตัวติดตั้ง

- `ci.yml` ทุก push เข้า `main` และทุก pull request: type-check, rustfmt, clippy, เทส และเช็กว่า TS bindings ตรงกับโค้ด
  (Linux และ Windows)
- `build.yml` กดรันเองได้ที่แท็บ Actions หรือ push tag เวอร์ชัน (`git tag v0.1.0 && git push origin v0.1.0`)
  ได้ตัวติดตั้ง Windows (`.msi`, `.exe`), macOS (`.dmg` รวม Apple silicon และ Intel) และ Linux (`.deb`, `.rpm`, `.AppImage`)
  ถ้าเป็น tag จะสร้าง draft release แนบไฟล์ทั้งหมดให้

ตัวติดตั้งยังไม่ได้ลงลายเซ็น (code signing) Windows SmartScreen และ macOS Gatekeeper จะเตือนตอนเปิดครั้งแรก

## ต่อจากนี้

- ลงลายเซ็นตัวติดตั้ง (Windows Authenticode, macOS notarization) และอัปเดตตัวแอปเองอัตโนมัติ
- แสดงขนาดที่โหลดไว้แล้วของงานที่หยุดชั่วคราวหลังเปิดแอปใหม่
- ตั้งชื่อไฟล์ตามรูปแบบที่กำหนดเอง
