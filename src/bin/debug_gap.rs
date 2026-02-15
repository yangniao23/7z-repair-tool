mod block;
mod file;
mod jpeg;
mod mov;

use block::{DecodeConfig, try_lzma2_decode};
use std::fs::File;
use std::io::Write;

fn main() -> std::io::Result<()> {
    let mut f = File::open("mysterious_gap.bin")?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut data)?;

    println!("Attempting to decompress mysterious_gap.bin ({} bytes)", data.len());

    let cfg = DecodeConfig {
        input_limit: 10 * 1024 * 1024,
        min_jpeg_size: 512,
        max_decode_size: 10 * 1024 * 1024,
    };

    // 冒頭からデコードを試行
    if let Some((decompressed, consumed)) = try_lzma2_decode(&data, 0, cfg) {
        println!("Success!");
        println!("Consumed: {} bytes", consumed);
        println!("Decompressed: {} bytes", decompressed.len());

        let mut out = File::create("gap_decompressed_rust.bin")?;
        out.write_all(&decompressed)?;
        println!("Written to gap_decompressed_rust.bin");
    } else {
        println!("Failed to decompress even with Rust engine.");
    }

    Ok(())
}
