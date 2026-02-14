use jpeg_decoder::Decoder;
use std::io::Cursor;

use crate::exif_utils::extract_exif_datetime;
use crate::file::{DecodedFile, FileDecoder, FileKind};

#[derive(Clone, Copy)]
pub struct JpegValidator {
    min_jpeg_size: usize,
}

impl JpegValidator {
    pub fn new(min_jpeg_size: usize) -> Self {
        Self { min_jpeg_size }
    }

    pub fn has_signature(&self, data: &[u8]) -> bool {
        if data.len() < self.min_jpeg_size {
            return false;
        }

        // JPEG開始マーカー（0xFF 0xD8）が先頭にあるか確認
        if data[0] == 0xFF && data[1] == 0xD8 {
            return true;
        }

        // または先頭1KB以内にあるか探索
        // （展開エラーでオフセットがずれている場合に対応）
        for i in 0..1024.min(data.len().saturating_sub(1)) {
            if data[i] == 0xFF && data[i + 1] == 0xD8 {
                return true;
            }
        }
        false
    }

    pub fn is_valid_structure(&self, data: &[u8]) -> bool {
        if data.len() < self.min_jpeg_size {
            return false;
        }

        // 修正点: decode() ではなく read_info() を使用
        // ヘッダのみを解析するため、ピクセルデコードより数千倍高速
        let mut decoder = Decoder::new(Cursor::new(data));
        decoder.read_info().is_ok()
    }
}

pub struct JpegScanner {
    validator: JpegValidator,
}

impl JpegScanner {
    pub fn new(min_jpeg_size: usize) -> Self {
        Self {
            validator: JpegValidator::new(min_jpeg_size),
        }
    }

    /// Generate filename from JPEG data based on EXIF datetime
    /// Returns "nom-exif_{id}" if EXIF data is missing
    pub fn generate_filename(&self, data: &[u8], id: usize) -> String {
        extract_exif_datetime(data).unwrap_or_else(|| format!("nom-exif_{:06}", id))
    }

    fn extract_raw_jpeg(&self, data: &[u8], start: usize) -> Option<Vec<u8>> {
        if start >= data.len() {
            return None;
        }
        let slice = &data[start..];

        // JPEG終了マーカー（0xFF 0xD9）を探索
        // iは2から開始（開始位置の0xFF 0xD8をスキップ）
        for i in 2..slice.len().saturating_sub(1) {
            if slice[i] == 0xFF && slice[i + 1] == 0xD9 {
                let end = i + 2;
                let potential_jpeg = &slice[..end];

                // 修正点: to_vec() する前に、スライスに対して read_info() を実行
                let mut decoder = Decoder::new(Cursor::new(potential_jpeg));
                if decoder.read_info().is_ok() {
                    return Some(potential_jpeg.to_vec());
                }
                
                // 偽の終端マーカーが多すぎる場合への対策（オプション）
                // if i > 10 * 1024 * 1024 { break; } // 10MB以上なら一旦諦めるなど
            }
        }
        None
    }

    fn scan_jpeg(&self, data: &[u8]) -> Vec<Vec<u8>> {
        let mut files = Vec::new();
        let mut i = 0;

        // JPEG始まりシグネチャ（0xFF 0xD8 0xFF）を全データから検索
        while i < data.len().saturating_sub(100) {
            if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
                // 見つかったJPEG開始位置から終了マーカー（0xFF 0xD9）まで抽出
                if let Some(jpeg_data) = self.extract_raw_jpeg(data, i) {
                    files.push(jpeg_data.clone());
                    // 抽出したJPEGサイズ分スキップして、重複検出を防止
                    i += jpeg_data.len();
                    continue;
                }
            }
            i += 1;
        }
        files
    }

    pub fn validator(&self) -> JpegValidator {
        self.validator
    }
}

impl FileDecoder for JpegScanner {
    fn kind(&self) -> FileKind {
        FileKind::Jpeg
    }

    fn scan(&self, data: &[u8]) -> Vec<DecodedFile> {
        self.scan_jpeg(data)
            .into_iter()
            .map(|jpeg| DecodedFile {
                kind: FileKind::Jpeg,
                data: jpeg,
            })
            .collect()
    }

    fn generate_filename(&self, data: &[u8], id: usize) -> String {
        self.generate_filename(data, id)
    }
}

#[cfg(test)]
mod tests {
    use super::JpegValidator;

    #[test]
    fn has_jpeg_signature_detects_header() {
        let data = vec![0xFF, 0xD8, 0xFF, 0x00, 0x00];
        let validator = JpegValidator::new(4);
        assert!(validator.has_signature(&data));
    }
}
