//! A screen recording as pictures, since an assistant reads those and not it.
//!
//! The whole of it is one picture: nine frames side by side, a ninth of the
//! recording apart, which costs about what one screenshot does. What a frame
//! there only hints at is then taken whole, by its moment.
//!
//! ffmpeg does the reading. It goes straight to each moment rather than through
//! the recording, so an hour of it takes no longer than a minute.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Result, bail};

use crate::neighbour::{self, Ran};

/// Names the ffmpeg to use; ffprobe is looked for beside it.
pub const FFMPEG_ENV: &str = "RIGGER_FFMPEG";
/// Frames in a row of the sheet, and rows in it.
pub const SIDE: usize = 3;
/// The longer side of one frame there. Larger, the sheet is made smaller again
/// by whoever looks at it.
const FRAME: usize = 512;
const PATIENCE: Duration = Duration::from_secs(120);

fn ffmpeg() -> Option<OsString> {
    neighbour::program("ffmpeg", FFMPEG_ENV)
}

fn ffprobe() -> Option<OsString> {
    let ffmpeg = PathBuf::from(ffmpeg()?);
    let name = ffmpeg.file_name()?.to_string_lossy().replace("ffmpeg", "ffprobe");
    Some(ffmpeg.with_file_name(name).into())
}

fn ask(program: Option<OsString>, args: &[OsString], recording: &Path) -> Result<String> {
    let ran = program.map_or(Ran::Absent, |program| neighbour::run(&program, args, PATIENCE));
    match ran {
        Ran::Said(said) => Ok(said),
        Ran::Absent => {
            let how = if cfg!(windows) {
                "`winget install Gyan.FFmpeg` brings it, for terminals opened after it"
            } else if cfg!(target_os = "macos") {
                "`brew install ffmpeg` brings it"
            } else {
                "the packages of the system have it"
            };
            bail!("recordings are read by ffmpeg, and it is not here: {how}")
        }
        Ran::Refused(why) => {
            // What of ffmpeg says it goes first: `[mov,mp4 @ 000001c8321e6300] ...`.
            let why = why.strip_prefix('[').and_then(|why| why.split_once("] ")).map_or(&*why, |(_, why)| why);
            bail!("cannot read {}: {why}", recording.display())
        }
    }
}

fn words(words: &str) -> Vec<OsString> {
    words.split(' ').map(OsString::from).collect()
}

/// How long a recording is, in seconds.
///
/// A recording a browser made says nothing of its length, being written while
/// it goes on: there it is the moment of its last frame.
pub fn length(recording: &Path) -> Result<f64> {
    let of = |entries: &str| {
        let mut args = words(&format!("-v error -select_streams v:0 -show_entries {entries} -of csv=p=0"));
        args.push(recording.into());
        ask(ffprobe(), &args, recording)
    };
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|seconds| *seconds > 0.0);
    let said = of("stream=codec_type,duration:format=duration")?;
    if !said.starts_with("video") {
        bail!("{} has no moving picture in it", recording.display());
    }
    if let Some(seconds) = said.split([',', '\n']).find_map(number) {
        return Ok(seconds);
    }
    let frames = of("packet=pts_time")?;
    match frames.lines().rev().find_map(|line| number(line.trim_end_matches([',', '\r']))) {
        Some(seconds) => Ok(seconds),
        None => bail!("{} has no moving picture in it", recording.display()),
    }
}

/// The moments a sheet shows: each in the middle of its own share, down to a
/// tenth of a second, so that what is said of a frame is where it was taken.
pub fn moments(length: f64) -> Vec<f64> {
    let count = SIDE * SIDE;
    let middle = |frame: usize| length * (frame as f64 + 0.5) / count as f64;
    (0..count).map(|frame| (middle(frame) * 10.0).floor() / 10.0).collect()
}

/// A moment as it is written: `1:23`, `0:02.5`, `1:02:03`.
pub fn spoken(moment: f64) -> String {
    let tenths = (moment * 10.0).round() as u64;
    let (hours, minutes, seconds) = (tenths / 36_000, tenths / 600 % 60, tenths / 10 % 60);
    let mut said = match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    };
    if !tenths.is_multiple_of(10) {
        said.push_str(&format!(".{}", tenths % 10));
    }
    said
}

/// Reads a moment as `spoken` writes it, or as a number of seconds.
pub fn moment(text: &str) -> Result<f64, String> {
    let wrong = || format!("'{text}' is no moment of a recording; write 1:23, 1:02:03 or a number of seconds");
    let mut parts = text.rsplit(':');
    let last = parts.next().unwrap_or_default();
    if !last.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(wrong());
    }
    let mut seconds: f64 = last.parse().map_err(|_| wrong())?;
    let mut worth = 60;
    for part in parts {
        let part: u32 = part.parse().map_err(|_| wrong())?;
        if worth > 3600 || seconds >= f64::from(worth) {
            return Err(wrong());
        }
        seconds += f64::from(part) * f64::from(worth);
        worth *= 60;
    }
    Ok(seconds)
}

/// Lays the frames at `moments` out on one picture, `SIDE` in a row.
pub fn sheet(recording: &Path, moments: &[f64], to: &Path) -> Result<()> {
    let mut args = words("-y -v error");
    let mut filter = String::new();
    for (frame, moment) in moments.iter().enumerate() {
        args.extend(words(&format!("-ss {moment} -i")));
        args.push(recording.into());
        filter.push_str(&format!(
            "[{frame}:v:0]trim=end_frame=1,setpts=PTS-STARTPTS,\
             scale={FRAME}:{FRAME}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1[f{frame}];"
        ));
    }
    filter.extend((0..moments.len()).map(|frame| format!("[f{frame}]")));
    filter.push_str(&format!("concat=n={},tile={SIDE}x{SIDE}:padding=4:color=0x808080[sheet]", moments.len()));
    args.push("-filter_complex".into());
    args.push(filter.into());
    args.extend(words("-map [sheet]"));
    picture(args, recording, to)
}

/// Takes the frame at `moment` whole.
pub fn frame(recording: &Path, moment: f64, to: &Path) -> Result<()> {
    let mut args = words(&format!("-y -v error -ss {moment} -i"));
    args.push(recording.into());
    args.extend(words("-map 0:v:0"));
    picture(args, recording, to)
}

fn picture(mut args: Vec<OsString>, recording: &Path, to: &Path) -> Result<()> {
    // The name is a name: a `%` in it is not where a number goes.
    args.extend(words("-frames:v 1 -update 1 -q:v 3"));
    args.push(to.into());
    ask(ffmpeg(), &args, recording)?;
    if !to.is_file() {
        bail!("ffmpeg found no frame there in {}", recording.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_shows_the_middle_of_every_ninth_of_the_recording() {
        assert_eq!(moments(90.0), [5.0, 15.0, 25.0, 35.0, 45.0, 55.0, 65.0, 75.0, 85.0]);
        // Never past the end, however short.
        assert!(moments(0.3).iter().all(|moment| *moment < 0.3));
    }

    #[test]
    fn a_moment_is_read_as_it_is_written() {
        for (seconds, said) in [(0.0, "0:00"), (2.5, "0:02.5"), (83.0, "1:23"), (3723.0, "1:02:03"), (59.96, "1:00")] {
            assert_eq!(spoken(seconds), said);
            assert!((moment(said).unwrap() - seconds).abs() < 0.1, "{said}");
        }
        assert_eq!(moment("83"), Ok(83.0));
        for wrong in ["", "1:", ":5", "1:75", "1:75:00", "-5", "a", "1:2:3:4", "inf", "1:-5"] {
            assert!(moment(wrong).is_err(), "{wrong}");
        }
    }
}
