use jpeg_decoder::Decoder;
use memmap2::Mmap;
use rayon::prelude::*;
use std::fs::{File, OpenOptions};
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

// ==========================================
// 設定
// ==========================================
const INPUT_FILE: &str = "/home/ksmt/repair/旧画像.7z";
const OUTPUT_DIR: &str = "/home/ksmt/repair/recovered_bruteforce";
const BAD_OUTPUT_DIR: &str = "/home/ksmt/repair/recovered_bruteforce_bad";

const SCAN_STEP: usize = 1;
const MAX_DECODE_SIZE: usize = 128 * 1024 * 1024;
const MIN_JPEG_SIZE: usize = 30 * 1024;
const INPUT_LIMIT: usize = 1024 * 1024 * 1024;

fn main() -> std::io::Result<()> {
    std::fs::create_dir_all(OUTPUT_DIR)?;
    std::fs::create_dir_all(BAD_OUTPUT_DIR)?;

    println!("LZMA2 Raw Brute-Force Recovery Tool");
    println!("===============================================");
    println!("入力: {}", INPUT_FILE);
    println!("スキャン間隔: {} bytes", SCAN_STEP);

    let file = File::open(INPUT_FILE)?;
    let mmap = unsafe { Mmap::map(&file)? };
    let total_size = mmap.len();

    println!(
        "ファイルサイズ: {:.2} GB",
        total_size as f64 / 1024.0 / 1024.0 / 1024.0
    );

    // 共有カウンタ
    let file_counter = AtomicUsize::new(0);
    let recovered_count = AtomicUsize::new(0);
    let processed_bytes = AtomicUsize::new(0);

    let block_size = 16 * 1024 * 1024;
    let num_blocks = (total_size + block_size - 1) / block_size;
    let blocks: Vec<usize> = (0..num_blocks).map(|i| i * block_size).collect();

    println!("並列処理開始: {} ブロック", blocks.len());

    blocks.par_iter().for_each(|&start_offset| {
        let end_offset = (start_offset + block_size).min(total_size);
        let chunk_len = end_offset - start_offset;

        // 進行状況表示 スレッドセーフに実行
        let current = processed_bytes.fetch_add(chunk_len, Ordering::Relaxed);
        if current % (500 * 1024 * 1024) < chunk_len {
            println!(
                "進行状況: {:.1}% 完了",
                (current as f64 / total_size as f64) * 100.0
            );
        }

        let mut local_offset = start_offset;
        while local_offset < end_offset {
            // ファイル末尾から1KBはスキャンしない
            if total_size - local_offset < 1024 {
                break;
            }

            let control = mmap[local_offset];
            let is_candidate = control == 0x01 || (control & 0x20) != 0 || control >= 0xE0;

            if is_candidate {
                if let Some(decompressed) = try_lzma2_decode(&mmap, local_offset) {
                    let files = scan_for_files(&decompressed);
                    if !files.is_empty() {
                        println!(
                            "  ★ ヒット! Offset: 0x{:x} (LZMA2) -> {} files",
                            local_offset,
                            files.len()
                        );
                        for (ext, data) in files {
                            save_file(
                                &data,
                                &format!("lzma_{}", ext),
                                local_offset,
                                &file_counter,
                                &recovered_count,
                            );
                        }
                    }
                }
            }

            local_offset += SCAN_STEP;
        }
    });

    println!("===============================================");
    println!("処理完了");
    println!("総抽出ファイル数: {}", file_counter.load(Ordering::SeqCst));
    println!(
        "検証通過(JPEG構造OK): {}",
        recovered_count.load(Ordering::SeqCst)
    );
    Ok(())
}

fn try_lzma2_decode(mmap: &[u8], offset: usize) -> Option<Vec<u8>> {
    use lzma_rs::lzma2_decompress;

    let available = mmap.len() - offset;
    if available < 5 {
        return None;
    }

    let input_limit = available.min(INPUT_LIMIT);
    let input_slice = &mmap[offset..offset + input_limit];
    let mut input = Cursor::new(input_slice);
    let mut output = Vec::new();

    match lzma2_decompress(&mut input, &mut output) {
        Ok(_) => {
            if output.len() > MIN_JPEG_SIZE && output.len() <= MAX_DECODE_SIZE {
                Some(output)
            } else {
                None
            }
        }
        Err(_) => {
            if output.len() > MIN_JPEG_SIZE
                && output.len() <= MAX_DECODE_SIZE
                && has_jpeg_signature(&output)
            {
                Some(output)
            } else {
                None
            }
        }
    }
}

fn extract_raw_jpeg(data: &[u8], start: usize) -> Option<Vec<u8>> {
    let limit = data.len();
    let slice = &data[start..limit];

    for i in 2..slice.len().saturating_sub(1) {
        if slice[i] == 0xFF && slice[i + 1] == 0xD9 {
            let end = start + i + 2;
            let jpeg_data = data[start..end].to_vec();
            if is_valid_jpeg_structure(&jpeg_data) {
                return Some(jpeg_data);
            }
        }
    }
    None
}

fn scan_for_files(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut i = 0;
    while i < data.len().saturating_sub(100) {
        if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
            if let Some(jpeg_data) = extract_raw_jpeg(data, i) {
                files.push(("jpg".to_string(), jpeg_data.clone()));
                i += jpeg_data.len();
                continue;
            }
        }
        i += 1;
    }
    files
}

fn has_jpeg_signature(data: &[u8]) -> bool {
    if data.len() < MIN_JPEG_SIZE {
        return false;
    }
    if data[0] == 0xFF && data[1] == 0xD8 {
        return true;
    }
    for i in 0..1024.min(data.len().saturating_sub(1)) {
        if data[i] == 0xFF && data[i + 1] == 0xD8 {
            return true;
        }
    }
    false
}

fn is_valid_jpeg_structure(data: &[u8]) -> bool {
    if data.len() < MIN_JPEG_SIZE {
        return false;
    }
    let mut decoder = Decoder::new(Cursor::new(data));
    decoder.decode().is_ok()
}

fn save_file(
    data: &[u8],
    type_prefix: &str,
    offset: usize,
    counter: &AtomicUsize,
    recovered: &AtomicUsize,
) {
    let is_good = is_valid_jpeg_structure(data);

    let id = counter.fetch_add(1, Ordering::Relaxed);
    let dir = if is_good {
        recovered.fetch_add(1, Ordering::Relaxed);
        OUTPUT_DIR
    } else {
        BAD_OUTPUT_DIR
    };

    let filename = format!("{}/{:06}_{}_off{:x}.jpg", dir, id, type_prefix, offset);
    if let Ok(mut f) = OpenOptions::new().create(true).write(true).open(filename) {
        let _ = f.write_all(data);
    }
}
