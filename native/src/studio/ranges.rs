//! Sound and film of the design, sent in pieces: a player asks for the part it needs (`Range`), and
//! Safari plays nothing from a server that has no answer to that. A file is never read whole into
//! memory.
//!
//! The rules are those of RFC 9110, section 14: one range is answered with 206, one that lies
//! behind the end with 416, and everything else (several ranges, another unit, text that is no
//! range) as if nothing had been asked for. `HEAD` has no ranges.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use super::api::{extname, mime, safe_join, QUIET_TAG};
use super::http::{method, status, write_error, write_head, Head};
use super::paths::DESIGN_BASE;
use crate::core::paths::{project_paths, Project};

/// The most one answer to an open range (`bytes=0-`) holds: the player asks again for the rest. A
/// film nobody plays would else keep its connection, and a browser opens six to one server.
const PIECE: u64 = 2 * 1024 * 1024;

/// What is sent of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// The bytes `first..=last`, which the file has.
    Bytes {
        first: u64,
        last: u64,
    },
    /// The range begins behind the end.
    Outside,
}

/// A number of a range; one that is too large for any file is the largest there is.
fn number(text: &str) -> Option<u64> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().unwrap_or(u64::MAX))
}

/// What the `Range` header `asked` wants of a file of `len` bytes.
pub fn part(asked: Option<&str>, len: u64) -> Part {
    let one = || {
        let (unit, range) = asked?.split_once('=')?;
        let (first, last) = range.trim().split_once('-')?;
        unit.trim()
            .eq_ignore_ascii_case("bytes")
            .then_some((first, last))
    };
    let Some((first, last)) = one() else {
        return Part::Whole;
    };
    match (number(first), number(last)) {
        // The last bytes of the file.
        (None, Some(count)) if first.is_empty() => match count.min(len) {
            0 => Part::Outside,
            count => Part::Bytes {
                first: len - count,
                last: len - 1,
            },
        },
        (Some(first), None) if last.is_empty() => match first < len {
            true => Part::Bytes {
                first,
                last: first.saturating_add(PIECE - 1).min(len - 1),
            },
            false => Part::Outside,
        },
        (Some(first), Some(last)) if first <= last => match first < len {
            true => Part::Bytes {
                first,
                last: last.min(len - 1),
            },
            false => Part::Outside,
        },
        _ => Part::Whole,
    }
}

/// A file of `design/` that is sent this way.
pub struct Media {
    file: File,
    len: u64,
    content_type: &'static str,
}

/// The sound or film at the decoded address `path`; `None` for everything else, which the routes
/// answer.
pub fn media(root: &Project, path: &str) -> Option<Media> {
    let place = safe_join(&project_paths(root).design, path.strip_prefix(DESIGN_BASE)?)?;
    let content_type = mime(&extname(&place.to_string_lossy()).to_lowercase())?;
    let plays = ["audio/", "video/"]
        .iter()
        .any(|kind| content_type.starts_with(kind));
    // Before it is opened: a pipe would be waited for.
    if !plays || !place.is_file() {
        return None;
    }
    let file = File::open(&place).ok()?;
    let len = file.metadata().ok()?.len();
    Some(Media {
        file,
        len,
        content_type,
    })
}

/// Whether `head` asks for what a frame shows: the browser would make a page of the file, and play it.
pub fn is_framed(head: &Head) -> bool {
    head.header("sec-fetch-dest")
        .is_some_and(|wanted| ["iframe", "frame", "embed", "object"].contains(&wanted))
}

/// The page a frame gets in the place of the file at `target`: it can be kept quiet.
pub fn page(target: &str) -> String {
    let src = crate::design::html::escape_attr(target);
    format!("<!doctype html><html><head>{QUIET_TAG}<meta charset=\"utf-8\"><style>html,body{{margin:0;height:100%}}video{{display:block;width:100%;height:100%}}</style></head><body><video controls src=\"{src}\"></video></body></html>")
}

/// Answer `head` with `media`.
pub fn send(stream: &mut impl Write, head: &Head, mut media: Media) -> io::Result<()> {
    let len = media.len;
    let reads = head.method() == method::GET;
    // The files have no version a client could name, so one that asks for its own gets all.
    let asked = head
        .header("range")
        .filter(|_| reads && head.header("if-range").is_none());
    let mut headers: Vec<(String, String)> = vec![
        ("Content-Type".into(), media.content_type.into()),
        ("Cache-Control".into(), "no-store".into()),
        ("Accept-Ranges".into(), "bytes".into()),
    ];
    let (code, first, count) = match part(asked, len) {
        Part::Whole => (status::OK, 0, len),
        Part::Bytes { first, last } => {
            headers.push((
                "Content-Range".into(),
                format!("bytes {first}-{last}/{len}"),
            ));
            (status::PARTIAL_CONTENT, first, last - first + 1)
        }
        Part::Outside => {
            headers.push(("Content-Range".into(), format!("bytes */{len}")));
            (status::RANGE_NOT_SATISFIABLE, 0, 0)
        }
    };
    if let Err(err) = media.file.seek(SeekFrom::Start(first)) {
        write_error(
            stream,
            head.method(),
            status::INTERNAL_SERVER_ERROR,
            &err.to_string(),
        );
        return Ok(());
    }
    headers.push(("Content-Length".into(), count.to_string()));
    write_head(stream, code, &headers)?;
    if reads {
        io::copy(&mut media.file.take(count), stream)?;
    }
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(first: u64, last: u64) -> Part {
        Part::Bytes { first, last }
    }

    #[test]
    fn a_range_is_cut_to_the_file() {
        for (asked, want) in [
            ("bytes=0-1", bytes(0, 1)),
            ("bytes=2-", bytes(2, 9)),
            ("bytes=9-9", bytes(9, 9)),
            ("bytes=4-400", bytes(4, 9)),
            ("bytes=-3", bytes(7, 9)),
            ("bytes=-30", bytes(0, 9)),
            ("Bytes = 1-2", bytes(1, 2)),
            ("bytes=3-99999999999999999999999999", bytes(3, 9)),
            ("bytes=-99999999999999999999999999", bytes(0, 9)),
        ] {
            assert_eq!(part(Some(asked), 10), want, "{asked}");
        }
    }

    #[test]
    fn a_range_behind_the_end_has_no_bytes() {
        for asked in [
            "bytes=10-",
            "bytes=10-20",
            "bytes=-0",
            "bytes=99999999999999999999999999-",
        ] {
            assert_eq!(part(Some(asked), 10), Part::Outside, "{asked}");
        }
        for asked in ["bytes=0-", "bytes=0-0", "bytes=-1"] {
            assert_eq!(part(Some(asked), 0), Part::Outside, "{asked} of nothing");
        }
    }

    /// What is no single range of bytes is left aside, as the RFC asks for.
    #[test]
    fn what_is_no_range_gets_the_whole_file() {
        for asked in [
            "",
            "bytes",
            "bytes=",
            "bytes=-",
            "bytes=5-2",
            "bytes=a-b",
            "bytes=+1-2",
            "bytes=1-+2",
            "bytes=--1",
            "bytes=-1-",
            "bytes=0x1-2",
            "bytes=1 -2",
            "bytes=\u{661}-2",
            "bytes=0-1,3-4",
            "bytes=0-,0-,0-,0-",
            "items=0-1",
            "0-1",
        ] {
            assert_eq!(part(Some(asked), 10), Part::Whole, "{asked:?}");
        }
        assert_eq!(part(None, 10), Part::Whole);
    }

    /// An open range ends where the piece does, and the next one goes on there.
    #[test]
    fn an_open_range_is_answered_in_pieces() {
        let len = PIECE + 5;
        assert_eq!(part(Some("bytes=0-"), len), bytes(0, PIECE - 1));
        let rest = format!("bytes={PIECE}-");
        assert_eq!(part(Some(&rest), len), bytes(PIECE, len - 1));
        let end = u64::MAX;
        let last = format!("bytes={}-", end - 1);
        assert_eq!(part(Some(&last), end), bytes(end - 1, end - 1));
    }
}
