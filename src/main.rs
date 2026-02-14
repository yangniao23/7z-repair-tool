mod block;
mod exif_utils;
mod file;
mod jpeg;
mod mov;

use block::{DecodeConfig, is_lzma2_candidate, try_lzma2_decode};
use exif_utils::{extract_exif_datetime, unique_filename, unique_filename_with_ext};
use file::{DecodedFile, DecoderRegistry};
use jpeg::{JpegScanner, JpegValidator};
use memmap2::Mmap;
use mov::MovScanner;
use rayon::prelude::*;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use toml::Value;

#[derive(Clone)]
struct Config {
    input_file: String,
    output_dir: String,
    bad_output_dir: String,
    scan_step: usize,
    max_decode_size: usize,
    min_jpeg_size: usize,
    input_limit: usize,
}

impl Config {
    fn load() -> Self {
        let content = std::fs::read_to_string("config.toml")
            .expect("Failed to read config.toml. Make sure the file exists.");
        let value = content
            .parse::<Value>()
            .expect("Failed to parse config.toml. Make sure it is properly formatted.");

        let get_str = |key: &str| {
            value
                .get(key)
                .and_then(|v| v.as_str())
                .map(String::from)
                .unwrap_or_else(|| panic!("{} must be specified in config.toml", key))
        };
        let get_usize = |key: &str| {
            value
                .get(key)
                .and_then(|v| v.as_integer())
                .map(|v| v as usize)
                .unwrap_or_else(|| panic!("{} must be specified in config.toml", key))
        };

        Self {
            input_file: get_str("input_file"),
            output_dir: get_str("output_dir"),
            bad_output_dir: get_str("bad_output_dir"),
            scan_step: get_usize("scan_step"),
            max_decode_size: get_usize("max_decode_size"),
            min_jpeg_size: get_usize("min_jpeg_size"),
            input_limit: get_usize("input_limit"),
        }
    }

    fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let mut config = Self::load();

        if let Some(i) = args.iter().position(|a| a == "-i" || a == "--input") {
            if let Some(file) = args.get(i + 1) {
                config.input_file = file.clone();
            }
        }
        if let Some(i) = args.iter().position(|a| a == "-o" || a == "--output") {
            if let Some(dir) = args.get(i + 1) {
                config.output_dir = dir.clone();
            }
        }
        if let Some(i) = args.iter().position(|a| a == "-b" || a == "--bad") {
            if let Some(dir) = args.get(i + 1) {
                config.bad_output_dir = dir.clone();
            }
        }

        config
    }
}

fn compute_offset_width(total_size: usize) -> usize {
    format!("{:x}", total_size).len()
}

fn main() -> std::io::Result<()> {
    let config = Config::from_args();
    let input_file = &config.input_file;

    std::fs::create_dir_all(&config.output_dir)?;
    std::fs::create_dir_all(&config.bad_output_dir)?;

    println!("LZMA2 Raw Brute-Force Recovery Tool");
    println!("===============================================");
    println!("入力: {}", input_file);
    println!("スキャン間隔: {} bytes", config.scan_step);

    // 破損7zファイルをメモリマップで読み込み
    let file = File::open(input_file)?;
    let mmap = unsafe { Mmap::map(&file)? };
    let total_size = mmap.len();
    let offset_width = compute_offset_width(total_size);

    println!(
        "ファイルサイズ: {:.2} GB",
        total_size as f64 / 1024.0 / 1024.0 / 1024.0
    );

    // スレッドセーフなカウンタ（AtomicUsize）を初期化
    let file_counter = AtomicUsize::new(0);
    let recovered_count = AtomicUsize::new(0);
    let processed_bytes = AtomicUsize::new(0);

    // ファイルを16MBブロックに分割して並列処理
    let block_size = 16 * 1024 * 1024;
    let num_blocks = (total_size + block_size - 1) / block_size;
    let blocks: Vec<usize> = (0..num_blocks).map(|i| i * block_size).collect();

    println!("並列処理開始: {} ブロック", blocks.len());

    let decode_cfg = DecodeConfig {
        input_limit: config.input_limit,
        min_jpeg_size: config.min_jpeg_size,
        max_decode_size: config.max_decode_size,
    };
    let registry = DecoderRegistry::new()
        .register(Box::new(JpegScanner::new(config.min_jpeg_size)))
        .register(Box::new(MovScanner::new()));
    let config = config.clone();
    // 各ブロックを並列処理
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
            // LZMA2のヘッダ最小サイズ(1バイト)では不十分なため、
            // ファイル末尾から1KB以内はスキャンをスキップ
            if total_size - local_offset < 1024 {
                break;
            }

            // LZMA2チャンク制御バイトを読み取る
            let control = mmap[local_offset];

            // LZMA2制御バイトの候補判定
            // - control == 0x01: 非圧縮・辞書リセットチャンク
            // - control >= 0xE0: 圧縮・辞書リセットチャンク
            let is_candidate = is_lzma2_candidate(control);

            if is_candidate {
                // 候補オフセットからLZMA2デコードを試行
                if let Some(decompressed) = try_lzma2_decode(&mmap, local_offset, decode_cfg) {
                    // 展開データからJPEG等のファイルを検索
                    let files = registry.scan_all(&decompressed);
                    if !files.is_empty() {
                        println!(
                            " LZMAブロックを発見しました Offset: 0x{:0width$x} (LZMA2) -> {} files, Block size: {} bytes",
                            local_offset,
                            files.len(),
                            decompressed.len(),
                            width = offset_width
                        );
                        // 抽出されたファイルを保存
                        for file in files {
                            save_file(&file, &file_counter, &recovered_count, &config);
                        }
                    }
                }
            }

            local_offset += config.scan_step;
        }
    });

    println!("===============================================");
    println!("処理完了");
    // SeqCstで完全なメモリ同期を取って最終結果を読み込み
    println!("総抽出ファイル数: {}", file_counter.load(Ordering::SeqCst));
    println!(
        "検証通過(JPEG構造OK): {}",
        recovered_count.load(Ordering::SeqCst)
    );
    Ok(())
}

fn save_file(file: &DecodedFile, counter: &AtomicUsize, recovered: &AtomicUsize, config: &Config) {
    let validator = JpegValidator::new(config.min_jpeg_size);
    let is_good = match file.kind {
        "jpg" => validator.is_valid_structure(&file.data),
        "mov" => true,
        _ => false,
    };

    // スレッドセーフなカウンタをインクリメント（atomicなので mutなし）
    let id = counter.fetch_add(1, Ordering::Relaxed);

    // 構造が有効なら "recovered_bruteforce"、無効なら "recovered_bruteforce_bad" に保存
    let dir = if is_good {
        recovered.fetch_add(1, Ordering::Relaxed);
        &config.output_dir
    } else {
        &config.bad_output_dir
    };

    let (base_name, ext) = match file.kind {
        "jpg" => (
            extract_exif_datetime(&file.data).unwrap_or_else(|| format!("noexif_{:06}", id)),
            "jpg",
        ),
        "mov" => (format!("mov_{:06}", id), "mov"),
        _ => (format!("unknown_{:06}", id), "bin"),
    };
    let filename = match ext {
        "jpg" => unique_filename(dir, &base_name),
        _ => unique_filename_with_ext(dir, &base_name, ext),
    };
    if let Ok(mut f) = OpenOptions::new().create(true).write(true).open(filename) {
        let _ = f.write_all(&file.data);
    }
}

#[cfg(test)]
mod tests {
    use super::compute_offset_width;

    #[test]
    fn compute_offset_width_hex_len() {
        assert_eq!(compute_offset_width(0), 1);
        assert_eq!(compute_offset_width(0xfff), 3);
        assert_eq!(compute_offset_width(0x1000), 4);
    }
}
