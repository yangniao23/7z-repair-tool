use jpeg_decoder::Decoder;
use std::io::Cursor;

pub fn extract_raw_jpeg(data: &[u8], start: usize, min_jpeg_size: usize) -> Option<Vec<u8>> {
    if start >= data.len() {
        return None;
    }
    let slice = &data[start..];

    // JPEG終了マーカー（0xFF 0xD9）を探索
    // iは2から開始（開始位置の0xFF 0xD8をスキップ）
    for i in 2..slice.len().saturating_sub(1) {
        if slice[i] == 0xFF && slice[i + 1] == 0xD9 {
            let end = start + i + 2;
            let jpeg_data = data[start..end].to_vec();

            // 抽出したデータの構造をJPEGデコーダで検証
            if is_valid_jpeg_structure(&jpeg_data, min_jpeg_size) {
                return Some(jpeg_data);
            }
        }
    }
    None
}

pub fn scan_for_files(data: &[u8], min_jpeg_size: usize) -> Vec<Vec<u8>> {
    let mut files = Vec::new();
    let mut i = 0;

    // JPEG始まりシグネチャ（0xFF 0xD8 0xFF）を全データから検索
    while i < data.len().saturating_sub(100) {
        if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
            // 見つかったJPEG開始位置から終了マーカー（0xFF 0xD9）まで抽出
            if let Some(jpeg_data) = extract_raw_jpeg(data, i, min_jpeg_size) {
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

pub fn has_jpeg_signature(data: &[u8], min_jpeg_size: usize) -> bool {
    if data.len() < min_jpeg_size {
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

pub fn is_valid_jpeg_structure(data: &[u8], min_jpeg_size: usize) -> bool {
    if data.len() < min_jpeg_size {
        return false;
    }

    // jpeg-decoderライブラリでJPEG構造を検証
    // （正式なデコードを試みることで、破損ファイルを除外）
    let mut decoder = Decoder::new(Cursor::new(data));
    decoder.decode().is_ok()
}

#[cfg(test)]
mod tests {
    use super::has_jpeg_signature;

    #[test]
    fn has_jpeg_signature_detects_header() {
        let data = vec![0xFF, 0xD8, 0xFF, 0x00, 0x00];
        assert!(has_jpeg_signature(&data, 4));
    }
}
