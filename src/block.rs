use std::io::Cursor;

use crate::jpeg::JpegValidator;

#[derive(Clone, Copy)]
pub struct DecodeConfig {
    pub input_limit: usize,
    pub min_jpeg_size: usize,
    pub max_decode_size: usize,
}

pub fn is_lzma2_candidate(control: u8) -> bool {
    // LZMA2 control byte candidates:
    // - 0x01: uncompressed with reset
    // - 0x02: uncompressed without reset
    // - 0x80..=0xBF: compressed chunks (standard)
    // - 0xC0..=0xFF: compressed chunks with property/dictionary reset
    control == 0x01 || control == 0x02 || (control >= 0x80)
}

/// Returns (decompressed_data, consumed_bytes) to enable accurate position tracking
pub fn try_lzma2_decode(mmap: &[u8], offset: usize, cfg: DecodeConfig) -> Option<(Vec<u8>, usize)> {
    use lzma_rs::lzma2_decompress;

    if offset >= mmap.len() {
        return None;
    }

    // 最小限のデータ確保確認
    let available = mmap.len() - offset;
    if available < 5 {
        return None;
    }

    let input_limit = available.min(cfg.input_limit);
    let input_slice = &mmap[offset..offset + input_limit];
    let mut input = Cursor::new(input_slice);
    let mut output = Vec::new();

    match lzma2_decompress(&mut input, &mut output) {
        Ok(_) => {
            let consumed = input.position() as usize;
            // 修正: 制限を極限まで下げ、デコード成功なら原則採用する
            if output.len() >= 4 && output.len() <= cfg.max_decode_size {
                Some((output, consumed))
            } else {
                None
            }
        }
        Err(_) => {
            let consumed = input.position() as usize;
            // エラー時でも、指定された最小サイズ以上のJPEG署名があれば救う
            let validator = JpegValidator::new(cfg.min_jpeg_size);
            if output.len() >= cfg.min_jpeg_size
                && output.len() <= cfg.max_decode_size
                && validator.has_signature(&output)
            {
                Some((output, consumed))
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DecodeConfig, is_lzma2_candidate, try_lzma2_decode};

    #[test]
    fn is_lzma2_candidate_matches_controls() {
        assert!(is_lzma2_candidate(0x01));
        assert!(is_lzma2_candidate(0x02));
        assert!(is_lzma2_candidate(0x80));
        assert!(is_lzma2_candidate(0xE0));
        assert!(!is_lzma2_candidate(0x00));
    }

    #[test]
    fn try_lzma2_decode_rejects_too_small() {
        let cfg = DecodeConfig {
            input_limit: 10,
            min_jpeg_size: 4,
            max_decode_size: 1024,
        };
        let data = vec![0x00, 0x00, 0x00, 0x00];
        assert!(try_lzma2_decode(&data, 0, cfg).is_none());
    }
}
