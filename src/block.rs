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

/// LZMA2デコードを試行し、可能な限り連続したチャンクを展開する
pub fn try_lzma2_decode(mmap: &[u8], offset: usize, cfg: DecodeConfig) -> Option<(Vec<u8>, usize)> {
    if offset >= mmap.len() {
        return None;
    }

    let available = mmap.len() - offset;
    if available < 5 {
        return None;
    }

    let input_limit = available.min(cfg.input_limit);
    let input_slice = &mmap[offset..offset + input_limit];
    let mut input = Cursor::new(input_slice);
    let mut output = Vec::new();

    // 修正: 最初のチャンクがリセットでなくても、とりあえずデコードを試みる
    // (非圧縮チャンク 0x02 や、辞書が不要な小さな圧縮データの救出のため)

    match lzma_rs::lzma2_decompress(&mut input, &mut output) {
        Ok(_) | Err(_) => {
            let consumed = input.position() as usize;
            
            if output.len() >= 4 && output.len() <= cfg.max_decode_size {
                // JPEG署名チェックまたはサイズによる判定
                let validator = JpegValidator::new(cfg.min_jpeg_size);
                if validator.has_signature(&output) || output.len() > 1024 * 1024 {
                    Some((output, consumed))
                } else if output.len() >= 4 {
                    // 小さなファイルも成功として返す（呼び出し側でさらに判断）
                    Some((output, consumed))
                } else {
                    None
                }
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
    fn chunk_type_checks() {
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
            min_jpeg_size: 512,
            max_decode_size: 1024,
        };
        let data = vec![0x00, 0x00, 0x00, 0x00];
        assert!(try_lzma2_decode(&data, 0, cfg).is_none());
    }
}
