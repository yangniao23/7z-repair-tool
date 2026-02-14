mod block;
mod exif_utils;
mod file;
mod jpeg;
mod mov;
mod wav;

use block::{DecodeConfig, is_lzma2_candidate, try_lzma2_decode};
use exif_utils::unique_filename_with_ext;
use file::{DecodedFile, DecoderRegistry, FileKind};
use jpeg::{JpegScanner, JpegValidator};
use memmap2::Mmap;
use mov::MovScanner;
use wav::WavScanner;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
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
        let content = std::fs::read_to_string("config.toml").expect("config.toml read failed");
        let value = content.parse::<Value>().expect("config.toml parse failed");
        let get_str = |key: &str| value.get(key).and_then(|v| v.as_str()).map(String::from).expect(key);
        let get_usize = |key: &str| value.get(key).and_then(|v| v.as_integer()).map(|v| v as usize).expect(key);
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
        let mut config = Self::load();
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "-i" || a == "--input") { if let Some(f) = args.get(i+1) { config.input_file = f.clone(); } }
        if let Some(i) = args.iter().position(|a| a == "-o" || a == "--output") { if let Some(d) = args.get(i+1) { config.output_dir = d.clone(); } }
        if let Some(i) = args.iter().position(|a| a == "-b" || a == "--bad") { if let Some(d) = args.get(i+1) { config.bad_output_dir = d.clone(); } }
        config
    }
}

struct Stats {
    file_counter: AtomicUsize,
    recovered_count: AtomicUsize,
    unparsed_ranges: Mutex<Vec<(usize, usize)>>,
}

static STATS: OnceCell<Arc<Stats>> = OnceCell::new();

fn main() -> std::io::Result<()> {
    let mut signals = Signals::new(&[SIGINT, SIGTERM]).unwrap();
    let stats = Arc::new(Stats {
        file_counter: AtomicUsize::new(0),
        recovered_count: AtomicUsize::new(0),
        unparsed_ranges: Mutex::new(Vec::new()),
    });
    STATS.set(stats.clone()).ok();

    let config = Config::from_args();
    let file = File::open(&config.input_file)?;
    let mmap = Arc::new(unsafe { Mmap::map(&file)? });
    let total_size = mmap.len();
    let offset_width = format!("{:x}", total_size).len();

    let sig_mmap = mmap.clone();
    std::thread::spawn(move || {
        for _ in signals.forever() {
            eprintln!("\n中断されました。最終統計を表示します...");
            if let Some(s) = STATS.get() {
                report(s, total_size, Some(&sig_mmap));
            }
            std::process::exit(130);
        }
    });

    println!("LZMA2 Recovery (Single-threaded Mode)");
    println!("ファイル: {}, サイズ: {:.2} GB", config.input_file, total_size as f64 / 1e9);

    let decode_cfg = DecodeConfig {
        input_limit: config.input_limit,
        min_jpeg_size: config.min_jpeg_size,
        max_decode_size: config.max_decode_size,
    };
    let registry = DecoderRegistry::new()
        .register(Box::new(JpegScanner::new(config.min_jpeg_size)))
        .register(Box::new(MovScanner::new()))
        .register(Box::new(WavScanner::new()));

    let mut offset = 0;
    let mut unparsed_start = None;

    while offset < total_size {
        if is_lzma2_candidate(mmap[offset]) {
            if let Some((decompressed, consumed)) = try_lzma2_decode(&mmap, offset, decode_cfg) {
                if let Some(start) = unparsed_start.take() {
                    stats.unparsed_ranges.lock().unwrap().push((start, offset));
                }

                let mut found = 0;
                registry.scan_all(&decompressed, |decoded| {
                    found += 1;
                    save_file(decoded, offset, offset_width, &stats, &config, &registry);
                });

                if found > 0 {
                    println!(" LZMAブロック発見: offset=0x{:0width$x} 展開={:.1}MiB -> {} files", offset, decompressed.len() as f64 / 1e6, found, width=offset_width);
                }
                offset += consumed;
                continue;
            }
        }

        if unparsed_start.is_none() { unparsed_start = Some(offset); }
        offset += 1;
    }

    if let Some(start) = unparsed_start {
        stats.unparsed_ranges.lock().unwrap().push((start, total_size));
    }

    report(&stats, total_size, Some(&mmap));
    Ok(())
}

fn save_file(file: DecodedFile, source_offset: usize, offset_width: usize, stats: &Stats, config: &Config, registry: &DecoderRegistry) {
    let validator = JpegValidator::new(config.min_jpeg_size);
    let is_good = match file.kind {
        FileKind::Jpeg => validator.is_valid_structure(&file.data),
        _ => true,
    };
    let id = stats.file_counter.fetch_add(1, Ordering::Relaxed);
    if is_good { stats.recovered_count.fetch_add(1, Ordering::Relaxed); }
    let dir = if is_good { &config.output_dir } else { &config.bad_output_dir };
    let base_name = registry.get_decoder_by_kind(file.kind).map(|d| d.generate_filename(&file.data, id)).unwrap_or_else(|| format!("unknown_{:06}", id));
    let filename = unique_filename_with_ext(dir, &base_name, file.kind.extension());

    if let Ok(mut f) = File::create(&filename) {
        let _ = f.write_all(&file.data);
        println!("出力: {} (offset 0x{:0width$x}) size: {:.3} MiB", filename, source_offset, file.data.len() as f64 / 1e6, width=offset_width);
    }
}

fn report(stats: &Stats, total_size: usize, mmap: Option<&Mmap>) {
    let mut ranges = stats.unparsed_ranges.lock().unwrap();
    ranges.sort_by_key(|r| r.0);
    
    // Merge consecutive ranges
    let mut merged = Vec::new();
    if let Some(&(mut start, mut end)) = ranges.first() {
        for &(s, e) in ranges.iter().skip(1) {
            if s <= end { end = end.max(e); } else { merged.push((start, end)); start = s; end = e; }
        }
        merged.push((start, end));
    }

    let total_unparsed: usize = merged.iter().map(|(s, e)| e - s).sum();
    let recovered = stats.recovered_count.load(Ordering::SeqCst);
    
    println!("\n===============================================");
    println!("処理完了");
    println!("総ファイルサイズ: {:.3} GiB", total_size as f64 / 1e9);
    println!("復元率: {:.2}%", (1.0 - (total_unparsed as f64 / total_size as f64)) * 100.0);
    println!("救出ファイル数: {}", recovered);
    println!("未解析領域: {} 区間 (計 {:.3} MiB)", merged.len(), total_unparsed as f64 / 1e6);
    
    if let Some(data) = mmap {
        let mut sorted = merged.clone();
        sorted.sort_by_key(|(s, e)| e - s);
        sorted.reverse();
        for (s, e) in sorted.iter().take(10) {
            println!("-- range 0x{:08x}-0x{:08x} (len {} bytes) --", s, e, e - s);
            let len = (e - s).min(64);
            for chunk in data[*s..*s+len].chunks(16) {
                println!("    {}", chunk.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(" "));
            }
        }
    }
    println!("===============================================");
}
