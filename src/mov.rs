use crate::file::{DecodedFile, FileDecoder, FileKind};
use nom_exif::*;
use std::io::Cursor;

/// Extract creation timestamp from QuickTime mvhd atom
/// Returns formatted string "YYYYMMDD_hhmmss" or None if not found
fn extract_mov_creation_date(data: &[u8]) -> Option<String> {
    // Search for mvhd (movie header) atom
    let mut i = 0;
    while i + 8 <= data.len() {
        if i + 4 > data.len() {
            break;
        }
        let size = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        if size < 8 || i + size > data.len() {
            i += 1;
            continue;
        }

        if &data[i + 4..i + 8] == b"mvhd" {
            // mvhd format:
            // [4] size
            // [4] "mvhd"
            // [1] version
            // [3] flags
            // [4] creation_time (version 0) or [8] (version 1)
            if i + 12 < data.len() {
                let version = data[i + 8];
                let timestamp_offset = if version == 1 { i + 16 } else { i + 12 };

                if timestamp_offset + 4 <= data.len() {
                    let timestamp = u32::from_be_bytes([
                        data[timestamp_offset],
                        data[timestamp_offset + 1],
                        data[timestamp_offset + 2],
                        data[timestamp_offset + 3],
                    ]);

                    // QuickTime epoch: 1904-01-01 00:00:00
                    // Unix epoch: 1970-01-01 00:00:00
                    // Difference: 2082844800 seconds
                    const QT_EPOCH_OFFSET: u32 = 2082844800;
                    if timestamp > QT_EPOCH_OFFSET {
                        let unix_time = timestamp - QT_EPOCH_OFFSET;
                        return format_unix_timestamp(unix_time as i64);
                    }
                }
            }
            break;
        }

        i += size;
    }
    None
}

/// Format Unix timestamp to "YYYYMMDD_hhmmss"
fn format_unix_timestamp(unix_time: i64) -> Option<String> {
    const SECONDS_PER_DAY: i64 = 86400;
    const SECONDS_PER_HOUR: i64 = 3600;
    const SECONDS_PER_MINUTE: i64 = 60;

    // Simple date calculation (ignoring leap seconds for simplicity)
    let days_since_epoch = unix_time / SECONDS_PER_DAY;
    let seconds_today = unix_time % SECONDS_PER_DAY;

    // Calculate year/month/day (approximate for recovery purposes)
    let year = 1970 + (days_since_epoch / 365) as i32;
    let day_of_year = (days_since_epoch % 365) as i32;

    // Rough month/day calculation (good enough for file naming)
    let (month, day) = if day_of_year < 31 {
        (1, day_of_year + 1)
    } else if day_of_year < 59 {
        (2, day_of_year - 30)
    } else if day_of_year < 90 {
        (3, day_of_year - 58)
    } else if day_of_year < 120 {
        (4, day_of_year - 89)
    } else if day_of_year < 151 {
        (5, day_of_year - 119)
    } else if day_of_year < 181 {
        (6, day_of_year - 150)
    } else if day_of_year < 212 {
        (7, day_of_year - 180)
    } else if day_of_year < 243 {
        (8, day_of_year - 211)
    } else if day_of_year < 273 {
        (9, day_of_year - 242)
    } else if day_of_year < 304 {
        (10, day_of_year - 272)
    } else if day_of_year < 334 {
        (11, day_of_year - 303)
    } else {
        (12, day_of_year - 333)
    };

    let hour = (seconds_today / SECONDS_PER_HOUR) as i32;
    let minute = ((seconds_today % SECONDS_PER_HOUR) / SECONDS_PER_MINUTE) as i32;
    let second = (seconds_today % SECONDS_PER_MINUTE) as i32;

    Some(format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        year, month, day, hour, minute, second
    ))
}

pub struct MovScanner;

impl MovScanner {
    pub fn new() -> Self {
        Self
    }

    /// Generate filename from MOV data based on QuickTime creation timestamp
    /// Returns "mov_{id}" if metadata is missing
    pub fn generate_filename(&self, data: &[u8], id: usize) -> String {
        extract_mov_creation_date(data).unwrap_or_else(|| format!("mov_{:06}", id))
    }

    fn read_u32_be(data: &[u8]) -> Option<u32> {
        if data.len() < 4 {
            return None;
        }
        Some(u32::from_be_bytes([data[0], data[1], data[2], data[3]]))
    }

    fn extract_mov_at(data: &[u8], offset: usize) -> Option<Vec<u8>> {
        let mut current_pos = offset;

        // 1. 最初が ftyp かチェック
        if current_pos + 8 > data.len() || &data[current_pos + 4..current_pos + 8] != b"ftyp" {
            return None;
        }

        let mut has_mdat = false;
        let mut has_moov = false;

        // 2. Atomを次々に辿る
        while current_pos + 8 <= data.len() {
            let size = Self::read_u32_be(&data[current_pos..current_pos + 4])? as usize;
            let kind = &data[current_pos + 4..current_pos + 8];

            // 不正なサイズが出たらそこで終端とする
            if size < 8 || current_pos + size > data.len() {
                break;
            }

            // Track important atoms
            if kind == b"mdat" {
                has_mdat = true;
            } else if kind == b"moov" {
                has_moov = true;
            }

            current_pos += size;

            // Both moov (metadata) and mdat (media data) found, likely complete file
            if has_moov && has_mdat {
                break;
            }
        }

        // Return extracted data if we moved forward
        if current_pos > offset {
            Some(data[offset..current_pos].to_vec())
        } else {
            None
        }
    }
    fn scan_mov(data: &[u8]) -> Vec<Vec<u8>> {
        let mut results = Vec::new();
        let mut i = 0;

        while i + 8 <= data.len() {
            if &data[i + 4..i + 8] == b"ftyp" {
                if let Some(mov) = Self::extract_mov_at(data, i) {
                    results.push(mov.clone());
                    i += mov.len();
                    continue;
                }
            }
            i += 1;
        }

        results
    }
}

impl FileDecoder for MovScanner {
    fn kind(&self) -> FileKind {
        FileKind::Mov
    }

    fn scan(&self, data: &[u8]) -> Vec<DecodedFile> {
        Self::scan_mov(data)
            .into_iter()
            .map(|mov| DecodedFile {
                kind: FileKind::Mov,
                data: mov,
            })
            .collect()
    }

    fn generate_filename(&self, data: &[u8], id: usize) -> String {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Option<String> {
            let mut parser = MediaParser::new();
            let ms = MediaSource::seekable(Cursor::new(data)).ok()?;
            if ms.has_track() {
                let info: TrackInfo = parser.parse(ms).ok()?;
                if let Some(EntryValue::Time(datetime)) = info.get(TrackInfoTag::CreateDate) {
                    return Some(datetime.format("%Y%m%d_%H%M%S").to_string());
                }
            }
            None
        }));

        if let Ok(Some(datetime_str)) = result {
            return datetime_str;
        }

        format!("mov_{:06}", id)
    }
}

#[cfg(test)]
mod tests {
    use super::MovScanner;

    #[test]
    fn scan_mov_finds_ftyp_box() {
        let mut data = Vec::new();
        data.extend_from_slice(&16u32.to_be_bytes());
        data.extend_from_slice(b"ftyp");
        data.extend_from_slice(b"isom0000");
        let results = MovScanner::scan_mov(&data);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].len(), 16);
    }

    #[test]
    fn extract_mov_with_moov_and_mdat() {
        let mut data = Vec::new();
        // ftyp box (16 bytes)
        data.extend_from_slice(&16u32.to_be_bytes());
        data.extend_from_slice(b"ftyp");
        data.extend_from_slice(b"isom0000");
        // moov box (16 bytes)
        data.extend_from_slice(&16u32.to_be_bytes());
        data.extend_from_slice(b"moov");
        data.extend_from_slice(&[0u8; 8]);
        // mdat box (32 bytes)
        data.extend_from_slice(&32u32.to_be_bytes());
        data.extend_from_slice(b"mdat");
        data.extend_from_slice(&[0xFFu8; 24]);

        let result = MovScanner::extract_mov_at(&data, 0);
        assert!(result.is_some());
        let mov = result.unwrap();
        // Should extract all boxes: 16 + 16 + 32 = 64 bytes
        assert_eq!(mov.len(), 64);
    }
}
