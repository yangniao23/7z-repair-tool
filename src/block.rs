use std::io::Cursor;

use crate::jpeg::JpegValidator;

#[derive(Clone, Copy)]
pub struct DecodeConfig {
    pub input_limit: usize,
    pub min_jpeg_size: usize,
    pub max_decode_size: usize,
}

pub fn is_lzma2_candidate(control: u8) -> bool {
    control == 0x01 || control >= 0xE0
}

pub fn try_lzma2_decode(mmap: &[u8], offset: usize, cfg: DecodeConfig) -> Option<Vec<u8>> {
    use lzma_rs::lzma2_decompress;

    if offset >= mmap.len() {
        return None;
    }

    // 最小限のデータ確保確認（制御バイト + 最小ヘッダ）
    let available = mmap.len() - offset;
    if available < 5 {
        return None;
    }

    // メモリ使用量制限のため、入力データ量を制限
    let input_limit = available.min(cfg.input_limit);
    let input_slice = &mmap[offset..offset + input_limit];
    let mut input = Cursor::new(input_slice);
    let mut output = Vec::new();

    // LZMA2デコード試行（lzma-rsライブラリ使用）
    match lzma2_decompress(&mut input, &mut output) {
        Ok(_) => {
            // デコード成功時：サイズ範囲内なら返す
            if output.len() > cfg.min_jpeg_size && output.len() <= cfg.max_decode_size {
                Some(output)
            } else {
                None
            }
        }
        Err(_) => {
            // デコード失敗時でも、JPEG署名があればリカバリ試行
            // （部分的なLZMA2ストリームでもファイルが抽出できる場合がある）
            let validator = JpegValidator::new(cfg.min_jpeg_size);
            if output.len() > cfg.min_jpeg_size
                && output.len() <= cfg.max_decode_size
                && validator.has_signature(&output)
            {
                Some(output)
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
