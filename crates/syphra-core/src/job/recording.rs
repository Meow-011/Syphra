//! What a live recording that was cut off left behind, and the name to save it
//! under.

use std::path::{Path, PathBuf};

use crate::fsutil;

/// The biggest media file, or `.part` of one, directly inside these folders: a
/// recording yt-dlp didn't get to finish.
pub(super) fn recording_left_behind(dirs: &[&Path]) -> Option<PathBuf> {
    dirs.iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            let media = fsutil::is_media_file(&path) || finished_name(&path).is_some();
            (meta.is_file() && media && meta.len() > 0).then_some((meta.len(), path))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, path)| path)
}

/// `v.mp4.part` → `v.mp4`: the name a recording FFmpeg is writing will get.
fn finished_name(path: &Path) -> Option<&Path> {
    let name = path.file_name()?.to_str()?;
    let finished = Path::new(name.strip_suffix(".part")?);
    fsutil::is_media_file(finished).then_some(finished)
}

/// The name to save a cut-off recording (`v.mp4.part`) under, by what it holds:
/// FFmpeg records an HLS stream as MPEG-TS whatever its final name (`v.ts`), and
/// others in their own format (`v.flv`, `v.mp3`). Else the name it would have had.
pub(super) fn as_saved_recording(path: &Path) -> Option<String> {
    let finished = finished_name(path)?;
    let ext = container_of(path).or_else(|| finished.extension()?.to_str())?;
    Some(finished.with_extension(ext).to_str()?.to_owned())
}

/// The kind of media file `path` holds, by its first bytes, as an extension.
fn container_of(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut head = Vec::with_capacity(189);
    std::fs::File::open(path)
        .ok()?
        .take(189)
        .read_to_end(&mut head)
        .ok()?;
    let at = |i: usize, bytes: &[u8]| head.get(i..i + bytes.len()) == Some(bytes);
    Some(
        if at(0, &[0x47]) && head.get(188).is_none_or(|b| *b == 0x47) {
            "ts"
        } else if at(0, b"FLV") {
            "flv"
        } else if at(4, b"ftyp") {
            "mp4"
        } else if at(0, b"OggS") {
            "ogg"
        } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
            "mkv"
        } else if at(0, b"ID3") {
            "mp3"
        } else if head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0 {
            // An audio frame: AAC's ADTS has no layer, MPEG audio (MP3) has one.
            if head[1] & 0x06 == 0 { "aac" } else { "mp3" }
        } else {
            return None;
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_off_recording_is_saved_as_what_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let (tmp, out) = (dir.path().join("tmp"), dir.path().join("out"));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(recording_left_behind(&[&tmp, &out]), None);
        // MPEG-TS: a sync byte every 188 bytes.
        let mut ts = vec![0u8; 4000];
        (ts[0], ts[188]) = (0x47, 0x47);
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part"), ts).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part-Frag7"), vec![0u8; 9000]).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].info.json"), vec![0u8; 9000]).unwrap();
        std::fs::write(out.join("Ep. 3 [x].jpg"), vec![0u8; 9000]).unwrap();
        let found = recording_left_behind(&[&tmp, &out]).unwrap();
        assert_eq!(found, tmp.join("Ep. 3 [x].mp4.part"));
        assert_eq!(as_saved_recording(&found).as_deref(), Some("Ep. 3 [x].ts"));
        // A finished file keeps its name; anything else isn't a recording.
        assert_eq!(as_saved_recording(&out.join("Ep. 3 [x].mp4")), None);
        assert_eq!(as_saved_recording(&out.join("notes.txt.part")), None);
        // Streams sent over plain HTTP are recorded in their own format.
        for (name, head, saved) in [
            ("Radio.mp3.part", &b"ID3\x04\0"[..], "Radio.mp3"),
            ("Radio.aac.part", &[0xFF, 0xF1, 0x50][..], "Radio.aac"),
            ("Show.mp4.part", &b"FLV\x01\x05"[..], "Show.flv"),
            ("Show.webm.part", &[0x1A, 0x45, 0xDF, 0xA3][..], "Show.mkv"),
            ("Odd.mp4.part", &b"????"[..], "Odd.mp4"),
        ] {
            let part = out.join(name);
            std::fs::write(&part, head).unwrap();
            assert_eq!(as_saved_recording(&part).as_deref(), Some(saved), "{name}");
            std::fs::remove_file(part).unwrap();
        }
        std::fs::write(out.join("Ep. 3 [x].mp4"), vec![0u8; 5000]).unwrap();
        assert_eq!(
            recording_left_behind(&[&tmp, &out]),
            Some(out.join("Ep. 3 [x].mp4"))
        );
    }
}
