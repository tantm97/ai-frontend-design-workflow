use std::path::PathBuf;

use super::*;

/// The small files of `tests/fixtures/media`.
fn fixture(name: &str) -> PathBuf {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests");
    tests.join("fixtures/media").join(name)
}

#[test]
fn every_format_says_how_long_it_plays() {
    for (name, kind) in [
        ("film.mp4", Kind::Film),
        ("film.webm", Kind::Film),
        ("tone.m4a", Kind::Sound),
        ("tone.mp3", Kind::Sound),
        ("tone.opus", Kind::Sound),
        ("tone.wav", Kind::Sound),
    ] {
        let found = media(&fixture(name)).unwrap();
        assert_eq!(found.kind, kind, "{name}");
        let seconds = found.seconds.unwrap();
        assert!((1.9..2.3).contains(&seconds), "{name}: {seconds}");
        assert!(found.bytes > 0);
    }
    let captions = media(&fixture("film.vtt")).unwrap();
    assert_eq!((captions.kind, captions.seconds), (Kind::Captions, None));
}

#[test]
fn a_still_picture_is_no_moving_one() {
    for name in ["moving.gif", "moving.png", "moving.webp", "moving.svg"] {
        let found = media(&fixture(name)).unwrap();
        assert_eq!(found.kind, Kind::MovingPicture, "{name}");
    }
    assert_eq!(media(&fixture("poster.png")), None);
    assert_eq!(media(&fixture("")), None);
    assert!(!is_moving("svg", b"<svg><rect/></svg>"));
}

/// Cut anywhere, or with any byte changed, a file is at worst one without a length.
#[test]
fn a_broken_file_does_no_harm() {
    let dir = crate::core::util::test_dir("media-broken");
    for name in ["film.mp4", "film.webm", "tone.mp3", "tone.opus", "tone.wav"] {
        let whole = std::fs::read(fixture(name)).unwrap();
        let file = dir.join(name);
        let heads = (0..600).step_by(7).chain([whole.len() - 1]);
        for cut in heads.filter(|cut| *cut < whole.len()) {
            std::fs::write(&file, &whole[..cut]).unwrap();
            let _ = media(&file).unwrap();
            for byte in [0, 0xFF] {
                let mut changed = whole.clone();
                changed[cut..(cut + 9).min(whole.len())].fill(byte);
                std::fs::write(&file, &changed).unwrap();
                let seconds = media(&file).unwrap().seconds;
                assert!(seconds.is_none_or(|s| s < MAX_SECONDS), "{name} {cut}");
            }
        }
    }
}

#[test]
fn sizes_and_lengths_are_written_as_people_read_them() {
    assert_eq!(size(12), "12 bytes");
    assert_eq!(size(850_999), "850 KB");
    assert_eq!(size(1_450_000), "1.4 MB");
    assert_eq!(length(5.6), "0:06");
    assert_eq!(length(3750.0), "1:02:30");
}

/// A WAV file that was written as a stream says it is as long as can be.
#[test]
fn a_sound_is_no_longer_than_its_file() {
    let dir = crate::core::util::test_dir("media-stream");
    let mut whole = std::fs::read(fixture("tone.wav")).unwrap();
    let data = whole.windows(4).position(|w| w == b"data").unwrap();
    whole[data + 4..data + 8].fill(0xFF);
    let file = dir.join("stream.wav");
    std::fs::write(&file, &whole).unwrap();
    let seconds = media(&file).unwrap().seconds.unwrap();
    assert!((1.9..2.3).contains(&seconds), "{seconds}");
}
