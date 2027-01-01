//! Sound, film and moving pictures of a design: which kind a file is, and how long it plays. Read
//! from the head (and for Ogg the end) of the file by plain rules, without a decoder: a length that
//! cannot be read is left out, and nothing a file says is trusted to be true of its size.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// What a file of the design plays as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Film,
    Sound,
    /// An animated GIF, PNG, WebP, AVIF or SVG.
    MovingPicture,
    /// The text of a film or a sound (WebVTT).
    Captions,
}

impl Kind {
    /// In the handoff and in a finding.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Film => "film",
            Kind::Sound => "sound",
            Kind::MovingPicture => "moving picture",
            Kind::Captions => "captions",
        }
    }
}

/// A file that plays, or belongs to one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Media {
    pub kind: Kind,
    pub bytes: u64,
    pub seconds: Option<f64>,
}

/// How much of a file is read to tell what it is.
const HEAD: u64 = 64 * 1024;
/// The most boxes or chunks that are walked over: a file of zero-sized ones would never end.
const STEPS: usize = 512;
/// The pictures that can have several frames.
const PICTURES: [&str; 6] = ["gif", "png", "apng", "webp", "avif", "svg"];
/// A length above this is not believed.
const MAX_SECONDS: f64 = 7.0 * 24.0 * 3600.0;

/// The ending of a file name, in small letters.
fn ending(name: &str) -> String {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    ending.to_ascii_lowercase()
}

/// The film or sound a name stands for; `.mov` too, though not every browser plays it.
pub fn plays(name: &str) -> Option<Kind> {
    match ending(name).as_str() {
        "mp4" | "m4v" | "webm" | "mov" => Some(Kind::Film),
        "mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "wav" => Some(Kind::Sound),
        _ => None,
    }
}

/// Whether a page can make a sound or move a film: it has an element for it, or a script.
pub fn can_play(html: &str) -> bool {
    let html = html.to_ascii_lowercase();
    [
        "<audio",
        "<video",
        "<script",
        "new audio",
        "audiocontext",
        "speechsynthesis",
    ]
    .iter()
    .any(|mark| html.contains(mark))
}

/// Whether the file at `path` is a picture that moves.
pub fn moves(path: &Path) -> bool {
    let ending = path.file_name().map(|n| ending(&n.to_string_lossy()));
    let Some(ending) = ending.filter(|e| PICTURES.contains(&e.as_str())) else {
        return false;
    };
    let head = File::open(path).ok().and_then(|mut file| head(&mut file));
    head.is_some_and(|head| is_moving(&ending, &head))
}

/// What the file at `path` plays as, its size and its length. `None` for every other file, a still
/// picture too.
pub fn media(path: &Path) -> Option<Media> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let of = |kind, seconds: Option<f64>| Media {
        kind,
        bytes: meta.len(),
        seconds: seconds.filter(|s| s.is_finite() && *s > 0.0 && *s < MAX_SECONDS),
    };
    let ending = ending(&name);
    if ending == "vtt" {
        return Some(of(Kind::Captions, None));
    }
    let mut file = File::open(path).ok()?;
    if let Some(kind) = plays(&name) {
        let seconds = match ending.as_str() {
            "mp4" | "m4v" | "mov" | "m4a" => mp4_seconds(&mut file, meta.len()),
            "webm" => webm_seconds(&head(&mut file)?),
            "wav" => wav_seconds(&mut file, meta.len()),
            "mp3" => mp3_seconds(&mut file, meta.len()),
            "ogg" | "oga" | "opus" => ogg_seconds(&mut file, meta.len()),
            _ => None,
        };
        return Some(of(kind, seconds));
    }
    moves(path).then(|| of(Kind::MovingPicture, None))
}

/// The first [`HEAD`] bytes.
fn head(file: &mut File) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.take(HEAD).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// `N` bytes from `at` on.
fn read_at<const N: usize>(file: &mut File, at: u64) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn has(bytes: &[u8], part: &[u8]) -> bool {
    place_of(bytes, part).is_some()
}

fn place_of(bytes: &[u8], part: &[u8]) -> Option<usize> {
    bytes.windows(part.len()).position(|w| w == part)
}

/// Whether the picture with this head has more than one frame.
fn is_moving(ending: &str, head: &[u8]) -> bool {
    match ending {
        // A control block before each frame.
        "gif" => {
            let frames = head.windows(3).filter(|w| *w == [0x21, 0xF9, 0x04]);
            has(head, b"NETSCAPE2.0") || frames.count() > 1
        }
        "png" | "apng" => {
            let data = place_of(head, b"IDAT").unwrap_or(head.len());
            has(&head[..data], b"acTL")
        }
        "webp" => head.get(12..16) == Some(b"VP8X") && head.get(20).is_some_and(|f| f & 2 != 0),
        "avif" => head
            .get(4..64.min(head.len()))
            .is_some_and(|b| has(b, b"avis")),
        _ => {
            let text = String::from_utf8_lossy(head);
            ["<animate", "<set ", "@keyframes"]
                .iter()
                .any(|mark| text.contains(mark))
        }
    }
}

fn ratio(part: u64, of: u64) -> Option<f64> {
    (of != 0).then(|| part as f64 / of as f64)
}

/// The place of the content of the box `name` between `at` and `end`, and where it ends.
fn mp4_box(file: &mut File, mut at: u64, end: u64, name: &[u8; 4]) -> Option<(u64, u64)> {
    for _ in 0..STEPS {
        let [a, b, c, d, kind @ ..] = read_at::<8>(file, at)?;
        let (size, header) = match u32::from_be_bytes([a, b, c, d]) {
            0 => (end.checked_sub(at)?, 8),
            1 => (u64::from_be_bytes(read_at(file, at.checked_add(8)?)?), 16),
            size => (u64::from(size), 8),
        };
        let next = at.checked_add(size).filter(|_| size >= header)?;
        if kind == *name {
            return Some((at + header, next.min(end)));
        }
        at = next;
        if at >= end {
            return None;
        }
    }
    None
}

fn mp4_seconds(file: &mut File, len: u64) -> Option<f64> {
    let (movie, end) = mp4_box(file, 0, len, b"moov")?;
    let (at, _) = mp4_box(file, movie, end, b"mvhd")?;
    let [version] = read_at::<1>(file, at)?;
    // The version and flags, two dates, then the time scale and the length.
    let (scale, length) = if version == 1 {
        let scale = read_at(file, at.checked_add(20)?)?;
        (
            scale,
            u64::from_be_bytes(read_at(file, at.checked_add(24)?)?),
        )
    } else {
        let scale = read_at(file, at.checked_add(12)?)?;
        let length = u32::from_be_bytes(read_at(file, at.checked_add(16)?)?);
        (scale, u64::from(length))
    };
    ratio(length, u64::from(u32::from_be_bytes(scale)))
}

fn wav_seconds(file: &mut File, len: u64) -> Option<f64> {
    let mut at = 12;
    let mut rate = None;
    for _ in 0..STEPS {
        let [name @ .., a, b, c, d] = read_at::<8>(file, at)?;
        let size = u64::from(u32::from_le_bytes([a, b, c, d]));
        match &name {
            b"fmt " => {
                let bytes = u32::from_le_bytes(read_at(file, at + 16)?);
                rate = Some(u64::from(bytes));
            }
            // Written as a stream, a file says the largest size there is.
            b"data" => return ratio(size.min(len.saturating_sub(at + 8)), rate?),
            _ => {}
        }
        at = at.checked_add(8 + size + size % 2)?;
    }
    None
}

/// The place of the last sample, which the last page names, over the samples of a second.
fn ogg_seconds(file: &mut File, len: u64) -> Option<f64> {
    let first = head(file)?;
    let (rate, skipped) = if let Some(at) = place_of(&first, b"OpusHead") {
        let skipped = first.get(at + 10..at + 12)?;
        (
            48_000,
            u64::from(u16::from_le_bytes(skipped.try_into().ok()?)),
        )
    } else {
        let at = place_of(&first, b"\x01vorbis")?;
        let rate = first.get(at + 12..at + 16)?;
        (u64::from(u32::from_le_bytes(rate.try_into().ok()?)), 0)
    };
    file.seek(SeekFrom::Start(len.saturating_sub(HEAD))).ok()?;
    let mut end = Vec::new();
    file.take(HEAD).read_to_end(&mut end).ok()?;
    let page = end.windows(4).rposition(|w| w == b"OggS")?;
    let last = end.get(page + 6..page + 14)?;
    let last = u64::from_le_bytes(last.try_into().ok()?);
    ratio(last.checked_sub(skipped)?, rate)
}

/// A number of EBML at `at`, and where it ends: an id keeps the bit that says how long it is.
fn ebml(bytes: &[u8], at: usize, is_id: bool) -> Option<(u64, usize)> {
    let first = *bytes.get(at)?;
    let more = first.leading_zeros() as usize;
    let rest = bytes.get(at + 1..at + 1 + more).filter(|_| more < 8)?;
    let kept = if is_id { 0xFF } else { 0x7F_u8 >> more };
    let start = u64::from(first & kept);
    let value = rest.iter().fold(start, |n, b| n << 8 | u64::from(*b));
    Some((value, at + 1 + more))
}

fn webm_seconds(head: &[u8]) -> Option<f64> {
    /// The elements that hold others, the units of the time, and the length in them.
    const SEGMENT: u64 = 0x1853_8067;
    const INFO: u64 = 0x1549_A966;
    const SCALE: u64 = 0x002A_D7B1;
    const LENGTH: u64 = 0x4489;
    let (mut at, mut scale, mut length) = (0, 1_000_000, None);
    for _ in 0..STEPS {
        let Some((id, size)) =
            ebml(head, at, true).and_then(|(id, next)| Some((id, ebml(head, next, false)?)))
        else {
            break;
        };
        let (size, content) = size;
        if id == SEGMENT || id == INFO {
            at = content;
            continue;
        }
        let end = content.checked_add(usize::try_from(size).ok()?)?;
        let value = || head.get(content..end);
        match (id, size) {
            (SCALE, 1..=8) => {
                scale = value()?.iter().fold(0, |n, b| n << 8 | u64::from(*b));
            }
            (LENGTH, 4) => {
                let bits = u32::from_be_bytes(value()?.try_into().ok()?);
                length = Some(f64::from(f32::from_bits(bits)));
            }
            (LENGTH, 8) => {
                let bits = u64::from_be_bytes(value()?.try_into().ok()?);
                length = Some(f64::from_bits(bits));
            }
            _ => {}
        }
        at = end;
    }
    Some(length? * ratio(scale, 1_000_000_000)?)
}

/// By the number of frames an encoder with a changing rate writes into the first one, else by the
/// rate of the first frame.
fn mp3_seconds(file: &mut File, len: u64) -> Option<f64> {
    /// Kilobits a second, of MPEG 1 and of MPEG 2 and 2.5 (layer III).
    const RATES: [[u64; 15]; 2] = [
        [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let tag = read_at::<10>(file, 0)?;
    let start = if tag.starts_with(b"ID3") {
        let size = tag[6..].iter();
        10 + size.fold(0, |n, b| n << 7 | u64::from(b & 0x7F))
    } else {
        0
    };
    let [sync, version, rates, _] = read_at::<4>(file, start)?;
    let is_layer_3 = sync == 0xFF && version & 0xE6 == 0xE2;
    let (old, shift) = match version >> 3 & 3 {
        3 => (0, 0),
        2 => (1, 1),
        0 => (1, 2),
        _ => return None,
    };
    let samples_a_second = [44_100_u64, 48_000, 32_000].get(usize::from(rates >> 2 & 3))? >> shift;
    let bits = *RATES[old].get(usize::from(rates >> 4))?;
    if !is_layer_3 || bits == 0 {
        return None;
    }
    let mut first = Vec::new();
    file.seek(SeekFrom::Start(start)).ok()?;
    file.take(200).read_to_end(&mut first).ok()?;
    let counted = [b"Xing", b"Info"].iter().find_map(|m| place_of(&first, *m));
    if let Some(at) = counted {
        let has_frames = first.get(at + 7).is_some_and(|flags| flags & 1 != 0);
        let frames = first.get(at + 8..at + 12).filter(|_| has_frames);
        if let Some(frames) = frames {
            let frames = u64::from(u32::from_be_bytes(frames.try_into().ok()?));
            let samples = if old == 0 { 1152 } else { 576 };
            return ratio(frames * samples, samples_a_second);
        }
    }
    ratio(len.checked_sub(start)?, bits * 125)
}

/// A size as people read it: `850 KB`, `1.4 MB`.
pub fn size(bytes: u64) -> String {
    const KB: u64 = 1000;
    const MB: u64 = KB * KB;
    match bytes {
        0..KB => format!("{bytes} bytes"),
        KB..MB => format!("{} KB", bytes / KB),
        _ => format!("{}.{} MB", bytes / MB, bytes % MB / (MB / 10)),
    }
}

/// A length as players show it: `0:06`, `1:02:30`.
pub fn length(seconds: f64) -> String {
    let all = seconds.round() as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests;
