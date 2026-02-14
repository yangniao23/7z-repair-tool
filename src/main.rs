mod block;
mod exif_utils;
mod file;
mod jpeg;
mod mov;

use block::{DecodeConfig, is_lzma2_candidate, try_lzma2_decode};
use exif_utils::{unique_filename, unique_filename_with_ext};
use file::{DecodedFile, DecoderRegistry, FileKind};
use jpeg::{JpegScanner, JpegValidator};
use memmap2::Mmap;
use mov::MovScanner;
use rayon::prelude::*;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;
use std::sync::atomic::{AtomicUsize, AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use toml::Value;
use signal_hook::consts::signal::*;
use signal_hook::iterator::Signals;
use once_cell::sync::OnceCell;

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

const PROGRESS_UPDATE_BYTES: usize = 256 * 1024;

struct StatsSnapshot {
    file_counter: Arc<AtomicUsize>,
    recovered_count: Arc<AtomicUsize>,
    processed_bytes: Arc<AtomicUsize>,
    padding_bytes: Arc<AtomicUsize>,
    unparsed_ranges: Arc<Mutex<Vec<(usize, usize)>>>,
    total_size: usize,
}

static STATS: OnceCell<StatsSnapshot> = OnceCell::new();

fn main() -> std::io::Result<()> {
    // Ctrl-C シグナルハンドラを設定
    let mut signals = match Signals::new(&[SIGINT, SIGTERM]) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("警告: シグナルハンドラの設定に失敗しました");
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "Signal setup failed"));
        }
    };
    
    let sigint_flag = Arc::new(AtomicBool::new(false));
    let snapshot_flag = Arc::new(AtomicBool::new(false));
    let sigint_flag_clone = sigint_flag.clone();
    
    std::thread::spawn(move || {
        for sig in signals.forever() {
            if sig == SIGINT || sig == SIGTERM {
                sigint_flag_clone.store(true, Ordering::SeqCst);
                eprintln!("\n\nCtrl-C を検出しました。処理を中断します...");
                if let Some(stats) = STATS.get() {
                    print_final_statistics(
                        stats.file_counter.as_ref(),
                        stats.recovered_count.as_ref(),
                        stats.processed_bytes.as_ref(),
                        stats.padding_bytes.as_ref(),
                        stats.total_size,
                    );
                    print_unparsed_ranges(&stats.unparsed_ranges, stats.total_size, None);
                }
                std::process::exit(130);
            }
        }
    });
    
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
    let file_counter = Arc::new(AtomicUsize::new(0));
    let recovered_count = Arc::new(AtomicUsize::new(0));
    let processed_bytes = Arc::new(AtomicUsize::new(0));
    let padding_bytes = Arc::new(AtomicUsize::new(0));
    let unparsed_ranges: Arc<Mutex<Vec<(usize, usize)>>> = Arc::new(Mutex::new(Vec::new()));

    let _ = STATS.set(StatsSnapshot {
        file_counter: file_counter.clone(),
        recovered_count: recovered_count.clone(),
        processed_bytes: processed_bytes.clone(),
        padding_bytes: padding_bytes.clone(),
        unparsed_ranges: unparsed_ranges.clone(),
        total_size,
    });

    // ファイルを128MiBブロックに分割して並列処理
    let block_size = 128 * 1024 * 1024;
    let num_blocks = (total_size + block_size - 1) / block_size;
    let blocks: Vec<usize> = (0..num_blocks).map(|i| i * block_size).collect();
    let end_offsets: Vec<usize> = blocks
        .iter()
        .map(|&start| (start + block_size).min(total_size))
        .collect();
    let block_offsets: Arc<Vec<AtomicUsize>> = Arc::new(
        blocks
            .iter()
            .map(|&start| AtomicUsize::new(start))
            .collect(),
    );
    let block_decoding: Arc<Vec<AtomicUsize>> = Arc::new(
        blocks.iter().map(|_| AtomicUsize::new(usize::MAX)).collect(),
    );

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
    let end_offsets = Arc::new(end_offsets);
    let block_offsets_snapshot = block_offsets.clone();
    let block_decoding_snapshot = block_decoding.clone();
    let end_offsets_snapshot = end_offsets.clone();
    let processed_bytes_snapshot = processed_bytes.clone();
    let padding_bytes_snapshot = padding_bytes.clone();
    let total_size_snapshot = total_size;
    let sigint_snapshot = sigint_flag.clone();
    let snapshot_request = snapshot_flag.clone();

    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut reader = BufReader::new(stdin);
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).is_err() {
                break;
            }
            if sigint_snapshot.load(Ordering::SeqCst) {
                break;
            }
            snapshot_request.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            print_progress_snapshot(
                &block_offsets_snapshot,
                &block_decoding_snapshot,
                &end_offsets_snapshot,
                &processed_bytes_snapshot,
                &padding_bytes_snapshot,
                total_size_snapshot,
            );
            snapshot_request.store(false, Ordering::SeqCst);
        }
    });
    // 各ブロックを並列処理
    let block_offsets = block_offsets.clone();
    let block_decoding = block_decoding.clone();
    let processed_bytes = processed_bytes.clone();
    let padding_bytes = padding_bytes.clone();
    let unparsed_ranges = unparsed_ranges.clone();
    let snapshot_flag = snapshot_flag.clone();

    blocks
        .par_iter()
        .enumerate()
        .for_each(|(block_index, &start_offset)| {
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
        let mut last_reported = start_offset;
        let mut unparsed_start: Option<usize> = None;
        let mut local_unparsed: Vec<(usize, usize)> = Vec::new();
        
        while local_offset < end_offset {
            // Ctrl-C で終了したか確認
            if sigint_flag.load(Ordering::SeqCst) {
                break;
            }

            if snapshot_flag.load(Ordering::Relaxed) {
                block_offsets[block_index].store(local_offset, Ordering::Relaxed);
                last_reported = local_offset;
            }
            
            // LZMA2のヘッダ最小サイズ(1バイト)では不十分なため、
            // ファイル末尾から200KiB以内はスキャンをスキップ
            if total_size - local_offset < 200 * 1024 {
                break;
            }

            // LZMA2チャンク制御バイトを読み取る
            let control = mmap[local_offset];

            // LZMA2制御バイトの候補判定
            // - control == 0x01: 非圧縮・辞書リセットチャンク
            // - control == 0x02: 非圧縮・辞書リセットなしチャンク
            // - control >= 0x80: 圧縮チャンク（0xE0以上は辞書リセットあり）
            let is_candidate = is_lzma2_candidate(control);

            if is_candidate {
                // 候補オフセットからLZMA2デコードを試行
                block_decoding[block_index].store(local_offset, Ordering::Relaxed);
                let decoded = try_lzma2_decode(&mmap, local_offset, decode_cfg);
                block_decoding[block_index].store(usize::MAX, Ordering::Relaxed);
                if let Some((decompressed, consumed)) = decoded {
                    if let Some(start) = unparsed_start.take() {
                        if start < local_offset {
                            local_unparsed.push((start, local_offset));
                        }
                    }
                    // 展開データからJPEG等のファイルを検索
                    let mut found = 0usize;
                    registry.scan_all(&decompressed, |file| {
                        found += 1;
                        save_file(
                            file,
                            local_offset,
                            block_index,
                            offset_width,
                            file_counter.as_ref(),
                            recovered_count.as_ref(),
                            &config,
                            &registry,
                        );
                    });
                    if found > 0 {
                        println!(
                            " LZMAブロック発見: block={:04} offset=0x{:0width$x} 消費={:0.3}MiB, 展開={:0.3}MiB -> {} files",
                            block_index,
                            local_offset,
                            consumed as f64 / 1024.0 / 1024.0,
                            decompressed.len() as f64 / 1024.0 / 1024.0,
                            found,
                            width = offset_width
                        );
                    }

                    // 【成功時】デコーダが消費した圧縮バイト数だけジャンプ
                    local_offset += consumed;
                    if local_offset.saturating_sub(last_reported) >= PROGRESS_UPDATE_BYTES {
                        block_offsets[block_index].store(local_offset, Ordering::Relaxed);
                        last_reported = local_offset;
                    }
                    continue;
                }
            }
            
            // 【失敗時・非候補時】パディングバイトをカウントして1バイト進む
            if unparsed_start.is_none() {
                unparsed_start = Some(local_offset);
            }
            padding_bytes.fetch_add(1, Ordering::Relaxed);
            local_offset += 1;

            if local_offset.saturating_sub(last_reported) >= PROGRESS_UPDATE_BYTES {
                block_offsets[block_index].store(local_offset, Ordering::Relaxed);
                last_reported = local_offset;
            }
        }

        if let Some(start) = unparsed_start.take() {
            if start < local_offset {
                local_unparsed.push((start, local_offset));
            }
        }
        if !local_unparsed.is_empty() {
            if let Ok(mut guard) = unparsed_ranges.lock() {
                guard.extend(local_unparsed);
            }
        }

        block_offsets[block_index].store(local_offset, Ordering::Relaxed);

    });

    // 最終統計情報を出力（Ctrl-Cまたはプログラム終了時）
    print_final_statistics(
        file_counter.as_ref(),
        recovered_count.as_ref(),
        processed_bytes.as_ref(),
        padding_bytes.as_ref(),
        total_size,
    );
    print_unparsed_ranges(&unparsed_ranges, total_size, Some(&mmap));
    
    Ok(())
}

fn save_file(
    file: DecodedFile,
    source_offset: usize,
    block_index: usize,
    offset_width: usize,
    counter: &AtomicUsize,
    recovered: &AtomicUsize,
    config: &Config,
    registry: &DecoderRegistry,
) {
    let validator = JpegValidator::new(config.min_jpeg_size);
    let is_good = match file.kind {
        FileKind::Jpeg => validator.is_valid_structure(&file.data),
        FileKind::Mov => true,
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

    // Delegate filename generation to the appropriate decoder
    let base_name = registry
        .get_decoder_by_kind(file.kind)
        .map(|decoder| decoder.generate_filename(&file.data, id))
        .unwrap_or_else(|| format!("unknown_{:06}", id));

    let ext = file.kind.extension();
    let filename = if ext == "jpg" {
        unique_filename(dir, &base_name)
    } else {
        unique_filename_with_ext(dir, &base_name, ext)
    };

    match OpenOptions::new().create(true).write(true).open(&filename) {
        Ok(mut f) => {
            if f.write_all(&file.data).is_ok() {
                println!(
                    "出力: {} (block {:04}, offset 0x{:0width$x}) size: {:0.3} MiB",
                    filename,
                    block_index,
                    source_offset,
                    file.data.len() as f64 / 1024.0 / 1024.0,
                    width = offset_width
                );
            } else {
                eprintln!("書き込み失敗: {}", filename);
            }
        }
        Err(err) => {
            eprintln!("ファイル作成失敗: {} ({})", filename, err);
        }
    }
}

fn print_final_statistics(
    file_counter: &AtomicUsize,
    recovered_count: &AtomicUsize,
    processed_bytes: &AtomicUsize,
    padding_bytes: &AtomicUsize,
    total_size: usize,
) {
    // SeqCstで完全なメモリ同期を取って最終結果を読み込み
    let total_files = file_counter.load(Ordering::SeqCst);
    let valid_files = recovered_count.load(Ordering::SeqCst);
    let scanned = processed_bytes.load(Ordering::SeqCst);
    let padding = padding_bytes.load(Ordering::SeqCst);
    
    // LZMA2アーカイブデータ = スキャン済みバイト - パディングバイト
    let archive_data = scanned.saturating_sub(padding);
    
    // 復元率の計算
    let recovery_rate = if total_size > 0 {
        (archive_data as f64 / total_size as f64) * 100.0
    } else {
        0.0
    };
    
    println!("\n===============================================");
    println!("処理完了（Ctrl-C またはプログラム終了）");
    println!("===============================================");
    println!("総ファイルサイズ: {:.3} GiB ({} bytes)", 
        total_size as f64 / 1024.0 / 1024.0 / 1024.0, total_size);
    println!("スキャン済みサイズ: {:.3} GiB ({} bytes)", 
        scanned as f64 / 1024.0 / 1024.0 / 1024.0, scanned);
    println!("パディング/非候補: {:.3} GiB ({} bytes)", 
        padding as f64 / 1024.0 / 1024.0 / 1024.0, padding);
    println!("LZMAアーカイブ推定: {:.3} GiB ({} bytes)", 
        archive_data as f64 / 1024.0 / 1024.0 / 1024.0, archive_data);
    println!("-------");
    println!("復元フェーズ:");
    println!("  総抽出ファイル数: {}", total_files);
    println!("  検証通過ファイル: {} (JPEG構造OK)", valid_files);
    if total_files > 0 {
        println!("  有効率: {:.1}%", (valid_files as f64 / total_files as f64) * 100.0);
    }
    println!("-------");
    println!("復元率: {:.2}% ({:.3} GiB / {:.3} GiB)", 
        recovery_rate,
        archive_data as f64 / 1024.0 / 1024.0 / 1024.0,
        total_size as f64 / 1024.0 / 1024.0 / 1024.0);
    println!("===============================================");
}

fn print_progress_snapshot(
    block_offsets: &Arc<Vec<AtomicUsize>>,
    block_decoding: &Arc<Vec<AtomicUsize>>,
    end_offsets: &Arc<Vec<usize>>,
    processed_bytes: &AtomicUsize,
    padding_bytes: &AtomicUsize,
    total_size: usize,
) {
    let scanned = processed_bytes.load(Ordering::SeqCst);
    let padding = padding_bytes.load(Ordering::SeqCst);
    let archive_data = scanned.saturating_sub(padding);
    let overall_rate = if total_size > 0 {
        (scanned as f64 / total_size as f64) * 100.0
    } else {
        0.0
    };

    let mut done_blocks = 0usize;
    let mut active: Vec<(usize, usize, usize, usize)> = Vec::new();

    for (i, end) in end_offsets.iter().enumerate() {
        let current = block_offsets[i].load(Ordering::Relaxed);
        let decoding_at = block_decoding[i].load(Ordering::Relaxed);
        if current >= *end {
            done_blocks += 1;
        } else {
            let start = if i == 0 { 0 } else { end_offsets[i - 1] };
            active.push((i, start, current, decoding_at));
        }
    }

    println!("\n========== 進捗スナップショット ==========");
    println!(
        "全体進捗: {:.2}% (スキャン {:.3} GiB / {:.3} GiB)",
        overall_rate,
        scanned as f64 / 1024.0 / 1024.0 / 1024.0,
        total_size as f64 / 1024.0 / 1024.0 / 1024.0
    );
    println!(
        "推定アーカイブ: {:.3} GiB, パディング: {:.3} GiB",
        archive_data as f64 / 1024.0 / 1024.0 / 1024.0,
        padding as f64 / 1024.0 / 1024.0 / 1024.0
    );
    println!("ブロック完了: {}/{}", done_blocks, end_offsets.len());

    active.sort_by_key(|(i, _, _, _)| *i);
    let show_count = active.len().min(6);
    if show_count == 0 {
        println!("稼働中ブロック: なし");
    } else {
        println!("稼働中ブロック(先頭{}件):", show_count);
        for (i, start, current, decoding_at) in active.into_iter().take(show_count) {
            let end = end_offsets[i];
            let local_total = end.saturating_sub(start).max(1);
            let display_offset = if decoding_at != usize::MAX {
                decoding_at
            } else {
                current
            };
            let local_done = display_offset.saturating_sub(start);
            let local_rate = (local_done as f64 / local_total as f64) * 100.0;
            if decoding_at != usize::MAX {
                println!(
                    "  block {:04}: offset=0x{:08x} {:.1}% (decoding)",
                    i,
                    display_offset,
                    local_rate
                );
            } else {
                println!(
                    "  block {:04}: offset=0x{:08x} {:.1}%",
                    i,
                    display_offset,
                    local_rate
                );
            }
        }
    }
    println!("==========================================");
}

fn print_unparsed_ranges(
    unparsed_ranges: &Arc<Mutex<Vec<(usize, usize)>>>,
    total_size: usize,
    data: Option<&[u8]>,
) {
    let mut ranges = match unparsed_ranges.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => {
            println!("未解析領域: ロック取得に失敗");
            return;
        }
    };
    if ranges.is_empty() {
        println!("未解析領域: なし");
        return;
    }

    ranges.sort_by_key(|(start, _)| *start);
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        if let Some((_m_start, m_end)) = merged.last_mut() {
            if *m_end >= start {
                if end > *m_end {
                    *m_end = end;
                }
                continue;
            }
        }
        merged.push((start, end));
    }

    let total_unparsed: usize = merged.iter().map(|(s, e)| e.saturating_sub(*s)).sum();
    let ratio = if total_size > 0 {
        (total_unparsed as f64 / total_size as f64) * 100.0
    } else {
        0.0
    };

    println!("-------");
    println!("未解析領域: {} 区間", merged.len());
    println!(
        "未解析合計: {:.3} GiB ({} bytes) / {:.2}%",
        total_unparsed as f64 / 1024.0 / 1024.0 / 1024.0,
        total_unparsed,
        ratio
    );

    let mut by_len = merged.clone();
    by_len.sort_by_key(|(s, e)| e.saturating_sub(*s));
    by_len.reverse();

    let show = by_len.len().min(10);
    println!("未解析区間 上位{}件:", show);
    for (start, end) in by_len.iter().take(show).copied() {
        let len = end.saturating_sub(start);
        println!(
            "  0x{:08x} - 0x{:08x}  ({:.3} MiB)",
            start,
            end,
            len as f64 / 1024.0 / 1024.0
        );
    }

    if let Some(buf) = data {
        let dump_before = 128usize;
        let dump_after = 128usize;
        let dump_inside = 128usize;
        println!("未解析区間ダンプ（前後{}B + 区間内{}B）:", dump_before, dump_inside);
        for (start, end) in by_len.into_iter().take(show) {
            let before_start = start.saturating_sub(dump_before);
            let before_end = start.min(buf.len());
            let after_start = end.min(buf.len());
            let after_end = end.saturating_add(dump_after).min(buf.len());
            let inside_end = (start.saturating_add(dump_inside)).min(end).min(buf.len());
            let inside_tail_start = if end > dump_inside {
                end.saturating_sub(dump_inside)
            } else {
                start
            };
            let inside_tail_start = inside_tail_start.min(end).min(buf.len());
            let inside_tail_end = end.min(buf.len());

            println!(
                "-- range 0x{:08x}-0x{:08x} (len {} bytes) --",
                start,
                end,
                end.saturating_sub(start)
            );
            if before_start < before_end {
                println!("  [before] 0x{:08x}-0x{:08x}", before_start, before_end);
                print_hex_lines(&buf[before_start..before_end]);
            } else {
                println!("  [before] (なし)");
            }
            if start < inside_end {
                println!("  [inside-head] 0x{:08x}-0x{:08x}", start, inside_end);
                print_hex_lines(&buf[start..inside_end]);
            } else {
                println!("  [inside-head] (なし)");
            }
            if inside_tail_start < inside_tail_end && inside_tail_start != start {
                println!("  [inside-tail] 0x{:08x}-0x{:08x}", inside_tail_start, inside_tail_end);
                print_hex_lines(&buf[inside_tail_start..inside_tail_end]);
            } else if inside_tail_start == start && inside_tail_end > start {
                println!("  [inside-tail] (headに同じ)");
            } else {
                println!("  [inside-tail] (なし)");
            }
            if after_start < after_end {
                println!("  [after ] 0x{:08x}-0x{:08x}", after_start, after_end);
                print_hex_lines(&buf[after_start..after_end]);
            } else {
                println!("  [after ] (なし)");
            }
        }
    } else {
        println!("未解析区間ダンプ: なし（Ctrl-C 終了時は省略）");
    }
    println!("-------");
}

fn print_hex_lines(data: &[u8]) {
    const PER_LINE: usize = 16;
    for chunk in data.chunks(PER_LINE) {
        let mut line = String::new();
        for b in chunk {
            line.push_str(&format!("{:02x} ", b));
        }
        println!("    {}", line.trim_end());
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
