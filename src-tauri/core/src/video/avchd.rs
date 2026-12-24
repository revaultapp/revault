//! AVCHD cameras (.mts) write the GPS position, date and camera data inside the
//! H.264 stream, in an SEI user-data message called MDPM. A stream copy keeps
//! it, and ffmpeg can only drop whole SEI units (`filter_units`), which also
//! drops the recovery points these files use as keyframes. So the message is
//! rewritten in place: same size, nothing else in the file changes.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use ffmpeg_sidecar::command::FfmpegCommand;

use super::{run_ffmpeg, PrivacyMode};

/// The message's UUID, then its name.
const MDPM: [u8; 20] = *b"\x17\xee\x8c\x60\xf8\x4d\x11\xd9\x8c\xd6\x08\x00\x20\x0c\x9a\x66MDPM";

/// Read size: a multiple of both MPEG-TS packet sizes, larger than any MPEG-PS packet.
const CHUNK: usize = 188 * 192 * 32;

/// Containers ffmpeg writes with every message in one piece, or in the MPEG-TS
/// or MPEG-PS packets `erase` follows.
const FOLLOWED: [&str; 12] = [
    "mp4", "mov", "m4v", "3gp", "avi", "mkv", "webm", "mts", "m2ts", "ts", "mpg", "mpeg",
];

fn extension(path: &Path) -> &str {
    path.extension().and_then(|e| e.to_str()).unwrap_or("")
}

/// Whether a stream copy to `output` can be delivered in this privacy mode:
/// not when it is H.264 in a container that cuts messages up, like WMV.
pub(super) fn can_copy(output: &Path, h264: bool, privacy: PrivacyMode) -> bool {
    privacy == PrivacyMode::Off || !h264 || FOLLOWED.contains(&extension(output))
}

/// Runs `cmd`, a stream copy that only lacks its output path, into `output` and
/// removes from the camera's own messages what the privacy mode promises.
pub(super) fn stream_copy(
    mut cmd: FfmpegCommand,
    input_path: &str,
    output: &Path,
    h264: bool,
    privacy: PrivacyMode,
    cancelled: &AtomicBool,
) -> Result<(), crate::Error> {
    if !can_copy(output, h264, privacy) {
        return Err(format!(
            "A .{} file can hide a location in its H.264 video that cannot be removed without \
             re-encoding. Compress the video instead, or turn video privacy off",
            extension(output)
        )
        .into());
    }
    cmd.arg(output);
    run_ffmpeg(cmd, input_path, 0.0, cancelled, output, "v", |_| {})?;
    if privacy != PrivacyMode::Off && h264 {
        erase_camera_data(output, privacy)?;
    }
    Ok(())
}

/// The recording date in the first MDPM message near the start of an original,
/// as RFC 3339. `None` when there is no message, or its date is not a real one.
/// Only this date leaves the message, which can also hold the location.
pub(super) fn recording_date(path: &Path) -> Option<String> {
    let mut chunk = Vec::new();
    let file = File::open(path).ok()?;
    file.take(CHUNK as u64).read_to_end(&mut chunk).ok()?;
    let layout = Layout::of(&chunk);
    let mut scanners: HashMap<u16, Scanner> = HashMap::new();
    let mut rest = &chunk[..];
    while let Some((size, payload)) = layout.packet(rest).filter(|_| !rest.is_empty()) {
        if let Some((stream, start)) = payload {
            let scanner = scanners.entry(stream).or_default();
            for &byte in rest[..size].iter().skip(start) {
                // Nothing is rewritten, so neither the offset nor the patches matter.
                let pushed = scanner.push(byte, 0, PrivacyMode::Smart, &mut Vec::new());
                pushed.ok()?;
                if scanner.left == 0 && !scanner.bytes.is_empty() {
                    return message_date(&unescape(&scanner.bytes));
                }
            }
        }
        rest = &rest[size..];
    }
    None
}

/// Tags 0x18 (zone, century, year, month) and 0x19 (day, hour, minute, second),
/// two decimal digits per byte but for the zone: 0x20 is the minus sign, 0x1E
/// the hours, 0x01 half an hour more (ExifTool, lib/Image/ExifTool/H264.pm).
fn message_date(message: &[u8]) -> Option<String> {
    let [&[0x18, zone, century, year, month], &[0x19, day, hour, minute, second]] =
        kept_entries(message, PrivacyMode::Smart)[..]
    else {
        return None;
    };
    let sign = if zone & 0x20 == 0 { '+' } else { '-' };
    let hours = zone >> 1 & 0x0F;
    let minutes = if zone & 1 == 0 { "00" } else { "30" };
    let date = format!(
        "{century:02x}{year:02x}-{month:02x}-{day:02x}T{hour:02x}:{minute:02x}:{second:02x}\
         {sign}{hours:02}:{minutes}"
    );
    let parsed = chrono::DateTime::parse_from_rfc3339(&date).ok()?;
    // MP4 counts from 1904 and would hold the year 0013 as 1984.
    (parsed.timestamp() > 0).then_some(date)
}

/// Finds MDPM messages in one elementary stream, fed byte by byte.
#[derive(Default)]
struct Scanner {
    /// The last 8 bytes, newest in the low byte.
    recent: u64,
    /// `recent` as it was before the UUID: the SEI type and size.
    header: u64,
    matched: usize,
    /// Message bytes still to come, not counting escape bytes.
    left: usize,
    zeros: usize,
    /// The message found so far, after its name: file offsets and bytes.
    offsets: Vec<u64>,
    bytes: Vec<u8>,
}

impl Scanner {
    fn push(
        &mut self,
        byte: u8,
        offset: u64,
        privacy: PrivacyMode,
        patches: &mut Vec<(u64, u8)>,
    ) -> std::io::Result<()> {
        if self.left > 0 || !self.bytes.is_empty() {
            // H.264 puts an extra 3 after two zeros; the SEI size does not count it.
            let escape = self.zeros >= 2 && byte == 3;
            if escape || self.left > 0 {
                if self.zeros >= 2 && byte == 1 {
                    // A start code: the message is cut short and what follows is not its own.
                    return Err(std::io::Error::other("the camera data is damaged"));
                }
                self.offsets.push(offset);
                self.bytes.push(byte);
                self.zeros = if byte == 0 { self.zeros + 1 } else { 0 };
                self.left -= usize::from(!escape);
                return Ok(());
            }
            self.flush(privacy, patches);
        }
        if byte == MDPM[self.matched] {
            if self.matched == 0 {
                self.header = self.recent;
            }
            self.matched += 1;
        } else {
            self.matched = 0;
            if byte == MDPM[0] {
                self.header = self.recent;
                self.matched = 1;
            }
        }
        self.recent = self.recent << 8 | u64::from(byte);
        if self.matched == MDPM.len() {
            self.matched = 0;
            let size = sei_size(self.header)
                .ok_or_else(|| std::io::Error::other("the camera data is damaged"))?;
            self.left = size.saturating_sub(MDPM.len());
        }
        Ok(())
    }

    fn flush(&mut self, privacy: PrivacyMode, patches: &mut Vec<(u64, u8)>) {
        let new = rewrite(&self.bytes, privacy);
        patches.extend(self.offsets.drain(..).zip(new));
        self.bytes.clear();
        (self.left, self.zeros) = (0, 0);
    }
}

/// Size of the SEI user-data message (type 5) whose header ends `header`:
/// `05 [FF ...] nn`, each FF adding 255.
fn sei_size(header: u64) -> Option<usize> {
    let mut back = header.to_le_bytes().into_iter();
    let mut size = usize::from(back.next()?);
    loop {
        match back.next()? {
            0xFF => size += 255,
            5 => return Some(size),
            _ => return None,
        }
    }
}

/// The message after its name with only the entries `privacy` keeps, padded so
/// it has the same size both as stored and as the decoder reads it.
fn rewrite(raw: &[u8], privacy: PrivacyMode) -> Vec<u8> {
    let message = unescape(raw);
    let kept = kept_entries(&message, privacy);
    if 1 + kept.len() * 5 == message.len() {
        return raw.to_vec(); // Nothing to take out.
    }
    [kept, Vec::new()]
        .iter()
        .find_map(|kept| {
            let mut body = vec![kept.len() as u8];
            body.extend(kept.iter().copied().flatten());
            let padding = message.len().checked_sub(body.len())?;
            // Zeros bring escape bytes: add as many as it takes to have the old number.
            (0..=padding).find_map(|zeros| {
                let mut body = body.clone();
                body.resize(body.len() + zeros, 0);
                body.resize(message.len(), 0xFF);
                Some(escape(&body)).filter(|new| new.len() == raw.len())
            })
        })
        .unwrap_or_else(|| vec![0xFF; raw.len()])
}

/// The entries of an MDPM message (a count, then a tag and 4 bytes each, in tag
/// order) that `privacy` promises to keep. It names what stays, so a location in
/// a tag nobody documented goes too. A list that does not add up keeps nothing.
///
/// Tags from ExifTool's MDPM table (lib/Image/ExifTool/H264.pm): 0x18-0x19
/// DateTimeOriginal, 0xE0 MakeModel, 0xE4-0xE6 Model, which only Sony (make
/// 0x0108) is known to write.
fn kept_entries(message: &[u8], privacy: PrivacyMode) -> Vec<&[u8; 5]> {
    let Some((&count, rest)) = message.split_first() else {
        return Vec::new();
    };
    let Some(list) = rest.get(..usize::from(count) * 5) else {
        return Vec::new();
    };
    let entries = list.as_chunks::<5>().0;
    if !entries.is_sorted_by(|a, b| a[0] < b[0]) {
        return Vec::new();
    }
    let sony = entries.iter().any(|e| e.starts_with(&[0xE0, 0x01, 0x08]));
    let keep = |tag| match tag {
        0x18 | 0x19 => matches!(privacy, PrivacyMode::GpsOnly | PrivacyMode::Smart),
        0xE0 => privacy == PrivacyMode::GpsOnly,
        0xE4..=0xE6 => privacy == PrivacyMode::GpsOnly && sony,
        _ => false,
    };
    entries.iter().filter(|e| keep(e[0])).collect()
}

/// Takes out the 3 that H.264 inserts after two zeros.
fn unescape(raw: &[u8]) -> Vec<u8> {
    let (mut out, mut zeros) = (Vec::new(), 0);
    for &byte in raw {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    out
}

/// Puts it back where H.264 needs it, the end included.
fn escape(message: &[u8]) -> Vec<u8> {
    let (mut out, mut zeros) = (Vec::new(), 0);
    for &byte in message {
        if zeros == 2 && byte <= 3 {
            out.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out.push(byte);
    }
    if zeros == 2 {
        out.push(3);
    }
    out
}

/// How the file splits its streams.
#[derive(Clone, Copy)]
enum Layout {
    /// MPEG-TS: packet size and sync-byte position, 188-byte packets or the
    /// 192-byte ones of AVCHD.
    Ts(usize, usize),
    /// MPEG-PS as ffmpeg writes .mpg: MPEG-1 packets that state their length.
    Ps,
    /// Every other container in FOLLOWED: read as one stream.
    Whole,
}

impl Layout {
    fn of(start: &[u8]) -> Self {
        let sync = |at: usize| start.get(at) == Some(&0x47);
        match [(188, 0), (192, 4)]
            .into_iter()
            .find(|&(size, at)| sync(at) && sync(at + size))
        {
            Some((size, at)) => Self::Ts(size, at),
            None if start.starts_with(&[0, 0, 1, 0xBA]) => Self::Ps,
            None => Self::Whole,
        }
    }

    /// Length of the packet `data` starts with and, if it carries stream data,
    /// its stream id and where that data starts. `None`: cut short, or not a packet.
    fn packet(self, data: &[u8]) -> Option<(usize, Option<(u16, usize)>)> {
        match self {
            Self::Whole => Some((data.len(), Some((0, 0)))),
            Self::Ts(size, sync) => {
                let packet = &data[..size.min(data.len())];
                let payload = packet.get(sync..).and_then(ts_payload);
                Some((
                    packet.len(),
                    payload.map(|(pid, start)| (pid, sync + start)),
                ))
            }
            Self::Ps => ps_packet(data),
        }
    }
}

/// Rewrites every MDPM message of a finished stream copy, or deletes the file
/// when that fails, so it can never be delivered with the location inside.
fn erase_camera_data(path: &Path, privacy: PrivacyMode) -> Result<(), String> {
    erase(path, privacy).map_err(|e| {
        let _ = std::fs::remove_file(path);
        format!("Cannot remove the location from the video: {e}. Compress the video instead")
    })
}

fn erase(path: &Path, privacy: PrivacyMode) -> std::io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut patches = Vec::new();
    // One scanner per stream: a message can span several packets.
    let mut scanners: HashMap<u16, Scanner> = HashMap::new();
    let mut chunk = Vec::new();
    let mut offset = 0u64;
    let mut layout = Layout::Whole;
    loop {
        chunk.clear();
        Read::by_ref(&mut file)
            .take(CHUNK as u64)
            .read_to_end(&mut chunk)?;
        if chunk.is_empty() {
            break;
        }
        if offset == 0 {
            layout = Layout::of(&chunk);
        }
        let mut rest = &chunk[..];
        while let Some((size, payload)) = layout.packet(rest).filter(|_| !rest.is_empty()) {
            if let Some((stream, start)) = payload {
                let scanner = scanners.entry(stream).or_default();
                for (i, &byte) in rest[..size].iter().enumerate().skip(start) {
                    scanner.push(byte, offset + i as u64, privacy, &mut patches)?;
                }
            }
            rest = &rest[size..];
            offset += size as u64;
        }
        // A packet cut by the end of the chunk is read again whole, from `offset`.
        if rest.len() == chunk.len() {
            return Err(std::io::Error::other("its packets cannot be followed"));
        }
        // Written chunk by chunk, so a long recording does not pile up in memory.
        write_patches(&mut file, &mut patches)?;
        file.seek(SeekFrom::Start(offset))?;
    }
    for scanner in scanners.values_mut() {
        scanner.flush(privacy, &mut patches);
    }
    write_patches(&mut file, &mut patches)
}

/// Stream id and payload start of one MPEG-TS packet, if it has a payload.
fn ts_payload(packet: &[u8]) -> Option<(u16, usize)> {
    let &[_, hi, lo, flags, adaptation, ..] = packet else {
        return None;
    };
    let start = match flags & 0x30 {
        0x10 => 4,
        0x30 => 5 + usize::from(adaptation),
        _ => return None,
    };
    Some((u16::from_be_bytes([hi & 0x1F, lo]), start))
}

/// `Layout::packet` for MPEG-PS. Anything but MPEG-1 headers is refused.
fn ps_packet(data: &[u8]) -> Option<(usize, Option<(u16, usize)>)> {
    let &[0, 0, 1, id, ..] = data else {
        return None;
    };
    let size = match id {
        0xB9 => 4, // end of the file
        0xBA if data.get(4)? >> 4 == 2 => 12,
        0xBB.. => 6 + usize::from(u16::from_be_bytes([*data.get(4)?, *data.get(5)?])),
        _ => return None,
    };
    let packet = data.get(..size)?;
    if !(0xE0..=0xEF).contains(&id) {
        return Some((size, None)); // not video
    }
    let mut start = 6 + packet[6..].iter().take_while(|&&b| b == 0xFF).count();
    if packet.get(start)? >> 6 == 1 {
        start += 2; // decoder buffer size
    }
    start += match packet.get(start)? >> 4 {
        2 => 5,  // one timestamp
        3 => 10, // two
        0 => 1,
        _ => return None,
    };
    Some((size, Some((u16::from(id), start))))
}

fn write_patches(file: &mut File, patches: &mut Vec<(u64, u8)>) -> std::io::Result<()> {
    for run in patches.chunk_by(|a, b| a.0 + 1 == b.0) {
        file.seek(SeekFrom::Start(run[0].0))?;
        file.write_all(&run.iter().map(|p| p.1).collect::<Vec<_>>())?;
    }
    patches.clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATE: [u8; 10] = [0x18, 0x12, 0x20, 0x13, 0x07, 0x19, 0x18, 0x01, 0x33, 0x35];
    const SONY: [u8; 5] = [0xE0, 0x01, 0x08, 0x30, 0x01];
    const MODEL: [u8; 5] = *b"\xE4HDR-";
    /// 40 degrees, then 0 minutes: the zeros make H.264 insert an escape byte.
    const GPS: [u8; 10] = [0xB2, 0, 40, 0, 1, 0xB3, 0, 0, 0, 1];
    /// A tag ExifTool does not know, which could hold anything.
    const UNKNOWN: [u8; 5] = *b"\xCF40.4";

    fn message(entries: &[&[u8]]) -> Vec<u8> {
        let list = entries.concat();
        [vec![(list.len() / 5) as u8], list].concat()
    }

    /// One SEI unit: an MDPM message, then a recovery point.
    fn sei_unit(message: &[u8]) -> Vec<u8> {
        let mut unit = vec![0, 0, 1, 6, 5, (MDPM.len() + message.len()) as u8];
        unit.extend(MDPM);
        unit.extend(escape(message));
        unit.extend([1, 1, 0xC4, 0x80]);
        unit
    }

    fn erased(bytes: &[u8], privacy: PrivacyMode) -> Result<Vec<u8>, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip");
        std::fs::write(&path, bytes).unwrap();
        erase_camera_data(&path, privacy).inspect_err(|_| assert!(!path.exists()))?;
        Ok(std::fs::read(&path).unwrap())
    }

    /// The unit keeps its size and everything around the message, whose entries
    /// are now `kept`.
    fn assert_holds(unit: &[u8], after: &[u8], kept: &[&[u8]]) {
        assert_eq!(unit.len(), after.len());
        let (before, after) = (unescape(&unit[3..]), unescape(&after[3..]));
        let (start, end) = (3 + MDPM.len(), before.len() - 4);
        assert_eq!(before[..start], after[..start]);
        assert_eq!(before[end..], after[end..]);
        let kept = message(kept);
        let padding = after[start..end].strip_prefix(&kept[..]).unwrap();
        assert!(padding.iter().all(|b| [0, 0xFF].contains(b)), "{after:x?}");
    }

    #[test]
    fn recording_date_reads_the_first_message() {
        let read = |bytes: &[u8]| {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("clip");
            std::fs::write(&path, bytes).unwrap();
            recording_date(&path)
        };
        let dated = |zone: u8, at: usize, value: u8| {
            let mut date = DATE;
            date[1] = zone;
            date[at] = value;
            read(&sei_unit(&message(&[&date, &GPS])))
        };
        let unit = sei_unit(&message(&[&DATE, &GPS, &SONY]));
        let expected = Some("2013-07-18T01:33:35+09:00".to_string());
        assert_eq!(read(&unit), expected);
        // The message ends the file, or a second one follows.
        assert_eq!(read(&unit[..unit.len() - 4]), expected);
        let mut later = DATE;
        later[4] = 0x08;
        let second = sei_unit(&message(&[&later]));
        assert_eq!(read(&[&unit[..], &second].concat()), expected);
        // Minus three and a half hours, with the summer time flag.
        let west = Some("2013-07-18T01:33:35-03:30".to_string());
        assert_eq!(dated(0x67, 0, 0x18), west);

        assert_eq!(dated(0x12, 4, 0x13), None, "month 13");
        assert_eq!(dated(0x12, 4, 0x0A), None, "not a decimal digit");
        // MP4 counts from 1904: it would hold the year 13 as 1984.
        assert_eq!(dated(0x12, 2, 0x00), None, "year 0013");
        assert_eq!(read(&unit[..40]), None, "cut by the end of the file");
        assert_eq!(read(&[&unit[..40], &unit[..]].concat()), None, "cut short");
        assert_eq!(read(&sei_unit(&message(&[&GPS, &SONY]))), None, "no date");
        assert_eq!(
            read(&sei_unit(&message(&[&DATE[..5]]))),
            None,
            "half a date"
        );
        assert_eq!(read(&[9; 5000]), None, "no message");
        assert_eq!(read(&[]), None, "empty file");
    }

    #[test]
    fn only_h264_in_a_container_that_cuts_it_is_refused() {
        let can = |name: &str, h264, privacy| can_copy(Path::new(name), h264, privacy);
        assert!(!can("a.wmv", true, PrivacyMode::GpsOnly));
        assert!(can("a.wmv", true, PrivacyMode::Off));
        assert!(can("a.wmv", false, PrivacyMode::Full));
        assert!(can("a.mpg", true, PrivacyMode::Full));
        assert!(can("a.mts", true, PrivacyMode::Full));
    }

    #[test]
    fn each_mode_keeps_only_what_it_promises() {
        let all = message(&[&DATE, &GPS, &UNKNOWN, &SONY, &MODEL]);
        let unit = sei_unit(&all);
        for (privacy, kept) in [
            (PrivacyMode::GpsOnly, &[&DATE[..], &SONY, &MODEL][..]),
            (PrivacyMode::Smart, &[&DATE[..]]),
            (PrivacyMode::Full, &[]),
        ] {
            assert_holds(&unit, &erased(&unit, privacy).unwrap(), kept);
        }

        // Only Sony is known to write its model there.
        let panasonic = [0xE0, 0x01, 0x03, 0x08, 0x12];
        let unit = sei_unit(&message(&[&GPS, &panasonic, &MODEL]));
        let out = erased(&unit, PrivacyMode::GpsOnly).unwrap();
        assert_holds(&unit, &out, &[&panasonic]);
    }

    #[test]
    fn a_date_that_ends_in_zeros_survives_when_nothing_else_is_there() {
        // Recorded on the hour: the message ends in two zeros and, before the
        // byte that ends the unit, H.264 needs no escape after them.
        let on_the_hour = [0x18, 0x12, 0x20, 0x13, 0x07, 0x19, 0x18, 0x01, 0, 0];
        let list = message(&[&on_the_hour]);
        let mut unit = vec![0, 0, 1, 6, 5, (MDPM.len() + list.len()) as u8];
        unit.extend(MDPM);
        unit.extend(list);
        unit.push(0x80);
        assert_eq!(erased(&unit, PrivacyMode::Smart).unwrap(), unit);
        assert_ne!(erased(&unit, PrivacyMode::Full).unwrap(), unit);
    }

    #[test]
    fn a_list_that_does_not_add_up_is_blanked() {
        let mut too_many = message(&[&DATE, &GPS]);
        too_many[0] = 5;
        for broken in [too_many, message(&[&GPS, &DATE])] {
            let unit = sei_unit(&broken);
            let out = erased(&unit, PrivacyMode::GpsOnly).unwrap();
            assert_holds(&unit, &out, &[]);
        }
    }

    #[test]
    fn rewrite_keeps_both_sizes_whatever_the_zeros() {
        // Every pattern of zeros in two entries and at the end of the message.
        for bits in 0..1u32 << 11 {
            let byte = |i: u32| if bits >> i & 1 == 1 { 0 } else { 2 };
            let mut all = vec![2, 0x18];
            all.extend((0..4).map(byte));
            all.push(0xB2);
            all.extend((4..11).map(byte));
            let raw = escape(&all);
            let out = rewrite(&raw, PrivacyMode::Smart);
            assert_eq!(out.len(), raw.len(), "{raw:x?}");
            let read = unescape(&out);
            assert_eq!(read.len(), all.len(), "{raw:x?} {out:x?}");
            assert_eq!((read[0], &read[1..6]), (1, &all[1..6]));
            assert!(read[6..].iter().all(|b| [0, 0xFF].contains(b)));
        }
    }

    #[test]
    fn erase_finds_a_message_split_between_reads() {
        let unit = sei_unit(&message(&[&DATE, &GPS]));
        // Another message right after it.
        for padding in [0, CHUNK - 35] {
            let file = [vec![9; padding], unit.clone(), unit.clone()].concat();
            let out = erased(&file, PrivacyMode::Smart).unwrap();
            assert_eq!(out[..padding], file[..padding]);
            let (first, second) = out[padding..].split_at(unit.len());
            assert_holds(&unit, first, &[&DATE]);
            assert_holds(&unit, second, &[&DATE]);
        }
    }

    #[test]
    fn erase_follows_a_message_split_between_ts_packets() {
        let unit = sei_unit(&message(&[&DATE, &GPS]));
        for (prefix, split) in [(0, 12), (4, 30), (4, 42)] {
            // Two video packets padded with an adaptation field, another
            // stream's packet between them.
            let packet = |pid: u8, data: &[u8]| {
                let mut p = vec![0; prefix];
                p.extend([0x47, 0, pid, 0x30, (183 - data.len()) as u8]);
                p.resize(prefix + 188 - data.len(), 0xFF);
                p.extend(data);
                p
            };
            let (head, tail) = unit.split_at(split);
            let file = [packet(1, head), packet(2, &[9; 50]), packet(1, tail)].concat();
            let out = erased(&file, PrivacyMode::Smart).unwrap();

            let size = prefix + 188;
            let video = [&out[size - head.len()..size], &out[3 * size - tail.len()..]].concat();
            assert_holds(&unit, &video, &[&DATE]);
            assert_eq!(out[size..2 * size], file[size..2 * size]);
        }
    }

    #[test]
    fn erase_follows_a_message_split_between_mpg_packets() {
        let unit = sei_unit(&message(&[&DATE, &GPS]));
        let pack = [0, 0, 1, 0xBA, 0x21, 0, 1, 0, 1, 0x80, 0, 1];
        let packet = |id: u8, header: &[u8], data: &[u8]| {
            let size = (header.len() + data.len()) as u16;
            [&[0, 0, 1, id], &size.to_be_bytes()[..], header, data].concat()
        };
        // The two headers ffmpeg writes: with timestamps, and stuffing with none.
        let (stamped, bare) = ([0x31; 10], [0xFF, 0xFF, 0x0F]);
        // Enough audio to also cut a packet at the end of a read.
        let audio = [&pack[..], &packet(0xC0, &[0x0F], &[9; 2000])].concat();
        for split in 4..unit.len() {
            let (head, tail) = unit.split_at(split);
            let first = [&pack[..], &packet(0xE2, &stamped, head)].concat();
            let second = [&pack[..], &packet(0xE2, &bare, tail)].concat();
            let gap = audio.repeat(CHUNK / audio.len() + 1);
            let end = [0, 0, 1, 0xB9];
            let file = [&first[..], &gap, &second, &end].concat();
            let out = erased(&file, PrivacyMode::Smart).unwrap();

            assert_eq!(file.len(), out.len());
            let (a, b) = (first.len(), first.len() + gap.len() + second.len());
            let video = [&out[a - head.len()..a], &out[b - tail.len()..b]].concat();
            assert_holds(&unit, &video, &[&DATE]);
            assert!(out[a..b - tail.len()] == file[a..b - tail.len()]);

            // A packet that ends early cannot be followed: no file is delivered.
            assert!(erased(&file[..b - 1], PrivacyMode::Smart).is_err());
        }
    }

    #[test]
    fn a_message_cut_by_the_next_unit_fails_and_leaves_no_file() {
        let unit = sei_unit(&message(&[&DATE, &GPS]));
        let cut = [&unit[..40], &unit[..]].concat();
        assert!(erased(&cut, PrivacyMode::Full).is_err());
    }

    #[test]
    fn erase_leaves_other_user_data_alone() {
        // Same shape, another UUID (x264's settings, a phone's own SEI).
        let mut unit = sei_unit(&message(&[&DATE, &GPS]));
        unit[6] = 0x18;
        assert_eq!(erased(&unit, PrivacyMode::Full).unwrap(), unit);
    }

    #[test]
    fn sei_size_reads_one_and_several_size_bytes() {
        assert_eq!(sei_size(0x06_05_2E), Some(46));
        assert_eq!(sei_size(0x06_05_FF_FF_0A), Some(520));
        assert_eq!(sei_size(0x06_04_2E), None);
    }
}
