//! AVCHD cameras (.mts) write the GPS position, date and camera data inside the
//! H.264 stream, in an SEI user-data message called MDPM. A stream copy keeps
//! it, and ffmpeg can only drop whole SEI units (`filter_units`), which also
//! drops the recovery points these files use as keyframes. So the message is
//! overwritten in place: same size, nothing else in the file changes.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// The message's UUID, then its name.
const MDPM: [u8; 20] = *b"\x17\xee\x8c\x60\xf8\x4d\x11\xd9\x8c\xd6\x08\x00\x20\x0c\x9a\x66MDPM";

/// Read size: a multiple of both MPEG-TS packet sizes.
const CHUNK: usize = 188 * 192 * 32;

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
    escapes: usize,
    /// File offsets of the message found so far.
    block: Vec<u64>,
}

impl Scanner {
    fn push(&mut self, byte: u8, offset: u64, patches: &mut Vec<(u64, u8)>) {
        if self.left > 0 || !self.block.is_empty() {
            // H.264 puts an extra 3 after two zeros; the SEI size does not count it.
            let escape = self.zeros >= 2 && byte == 3;
            if escape || self.left > 0 {
                self.block.push(offset);
                self.zeros = if byte == 0 { self.zeros + 1 } else { 0 };
                if escape {
                    self.escapes += 1;
                } else {
                    self.left -= 1;
                }
                return;
            }
            self.flush(patches);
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
            self.left = sei_size(self.header)
                .unwrap_or(0)
                .saturating_sub(MDPM.len());
        }
    }

    /// Overwrites the message with 1s. It keeps as many escape bytes as it had,
    /// so the decoder still reads the same size.
    fn flush(&mut self, patches: &mut Vec<(u64, u8)>) {
        let fill = [0, 0, 3].repeat(self.escapes);
        let fill = fill.into_iter().chain(std::iter::repeat(1));
        patches.extend(self.block.drain(..).zip(fill));
        (self.left, self.zeros, self.escapes) = (0, 0, 0);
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

/// Packet size and sync-byte position of an MPEG-TS file: 188-byte packets, or
/// the 192-byte ones of AVCHD. `None` for any other container.
fn ts_layout(start: &[u8]) -> Option<(usize, usize)> {
    [(188, 0), (192, 4)].into_iter().find(|&(size, sync)| {
        start.get(sync) == Some(&0x47) && start.get(sync + size) == Some(&0x47)
    })
}

/// Erases every MDPM message of a finished stream copy, or deletes the file
/// when that fails, so it can never be delivered with the location inside.
pub(super) fn erase_camera_data(path: &Path) -> Result<(), String> {
    erase(path).map_err(|e| {
        let _ = std::fs::remove_file(path);
        format!("Cannot remove the camera data from the video: {e}")
    })
}

fn erase(path: &Path) -> std::io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let mut patches = Vec::new();
    // One scanner per MPEG-TS stream (PID): a message can span several packets.
    // shortcut: every other container is read as one piece, which MP4, MOV, MKV
    // and AVI are; H.264 in an MPEG program stream (.mpg) would need its own split.
    let mut scanners: HashMap<u16, Scanner> = HashMap::new();
    let mut chunk = Vec::new();
    let mut offset = 0u64;
    let mut layout = None;
    loop {
        chunk.clear();
        Read::by_ref(&mut file)
            .take(CHUNK as u64)
            .read_to_end(&mut chunk)?;
        if chunk.is_empty() {
            break;
        }
        if offset == 0 {
            layout = ts_layout(&chunk);
        }
        let (size, sync) = layout.unwrap_or((chunk.len(), 0));
        for packet in chunk.chunks(size) {
            let packet_at = offset;
            offset += packet.len() as u64;
            let (pid, start) = match layout {
                None => (0, 0),
                Some(_) => match packet.get(sync..).and_then(ts_payload) {
                    Some((pid, start)) => (pid, sync + start),
                    None => continue,
                },
            };
            let scanner = scanners.entry(pid).or_default();
            for (i, &byte) in packet.iter().enumerate().skip(start) {
                scanner.push(byte, packet_at + i as u64, &mut patches);
            }
        }
        // Written chunk by chunk, so a long recording does not pile up in memory.
        write_patches(&mut file, &mut patches)?;
        file.seek(SeekFrom::Start(offset))?;
    }
    for scanner in scanners.values_mut() {
        scanner.flush(&mut patches);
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

    /// The location as the camera writes it: tag 0xB2, 40 degrees; the zeros
    /// make H.264 insert an escape byte.
    const GPS: [u8; 10] = [0xB2, 0, 40, 0, 1, 0xB6, 0, 0, 0, 1];

    /// One SEI unit: an MDPM message ending in GPS, then a recovery point.
    fn sei_unit() -> Vec<u8> {
        let mut unit = vec![0, 0, 1, 6, 5, (MDPM.len() + 1 + GPS.len()) as u8];
        unit.extend(MDPM);
        unit.extend([2, 0xB2, 0, 40, 0, 1, 0xB6, 0, 0, 3, 0, 1]);
        unit.extend([6, 1, 0xC4, 0x80]);
        unit
    }

    fn erased(bytes: &[u8]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip");
        std::fs::write(&path, bytes).unwrap();
        erase_camera_data(&path).unwrap();
        std::fs::read(&path).unwrap()
    }

    fn unescape(unit: &[u8]) -> Vec<u8> {
        let (mut out, mut zeros) = (Vec::new(), 0);
        for &b in unit {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            out.push(b);
        }
        out
    }

    fn assert_only_the_message_changed(before: &[u8], after: &[u8]) {
        assert_eq!(before.len(), after.len());
        // Escapes apart, the message keeps its size and the rest its bytes.
        let (before, after) = (unescape(&before[3..]), unescape(&after[3..]));
        let message = 3 + MDPM.len();
        let end = message + 1 + GPS.len();
        assert_eq!(before[..message], after[..message]);
        assert_eq!(before[end..], after[end..]);
        assert!(after[message..end].iter().all(|b| *b <= 1), "{after:x?}");
    }

    #[test]
    fn erase_blanks_the_message_and_keeps_the_next_one() {
        let unit = sei_unit();
        // At the start, then across two reads with another message after it.
        for padding in [0, CHUNK - 35] {
            let file = [vec![9; padding], unit.clone(), unit.clone()].concat();
            let out = erased(&file);
            assert_eq!(out[..padding], file[..padding]);
            let (first, second) = out[padding..].split_at(unit.len());
            assert_only_the_message_changed(&unit, first);
            assert_only_the_message_changed(&unit, second);
        }
    }

    #[test]
    fn erase_follows_a_message_split_between_ts_packets() {
        let unit = sei_unit();
        for (prefix, split) in [(0, 12), (4, 30), (4, 35)] {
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
            let out = erased(&file);

            let size = prefix + 188;
            let video = [&out[size - head.len()..size], &out[3 * size - tail.len()..]].concat();
            assert_only_the_message_changed(&unit, &video);
            assert_eq!(out[size..2 * size], file[size..2 * size]);
        }
    }

    #[test]
    fn erase_leaves_other_user_data_alone() {
        // Same shape, another UUID (x264's settings, a phone's own SEI).
        let mut unit = sei_unit();
        unit[6] = 0x18;
        assert_eq!(erased(&unit), unit);
    }

    #[test]
    fn sei_size_reads_one_and_several_size_bytes() {
        assert_eq!(sei_size(0x06_05_2E), Some(46));
        assert_eq!(sei_size(0x06_05_FF_FF_0A), Some(520));
        assert_eq!(sei_size(0x06_04_2E), None);
    }
}
