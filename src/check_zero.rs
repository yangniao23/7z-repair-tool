use memmap2::Mmap;
use rayon::prelude::*;
use std::fs::File;

const INPUT_FILE: &str = "/home/ksmt/repair/旧画像.7z";

fn main() -> std::io::Result<()> {
    println!("File Data Map Viewer");
    println!("====================");

    let file = File::open(INPUT_FILE)?;
    let mmap = unsafe { Mmap::map(&file)? };
    let total_size = mmap.len();

    // 4.7GBを 1000分割して表示 (1ブロック = 約4.7MB)
    let num_blocks = 1000;
    let block_size = total_size / num_blocks;

    println!(
        "Total Size: {:.2} GB",
        total_size as f64 / 1024.0 / 1024.0 / 1024.0
    );
    println!(
        "Map Resolution: 1 block = {:.2} MB",
        block_size as f64 / 1024.0 / 1024.0
    );
    println!("[#] = Data, [.] = All Zero\n");

    let map: Vec<char> = (0..num_blocks)
        .into_par_iter()
        .map(|i| {
            let start = i * block_size;
            let end = (start + block_size).min(total_size);
            let slice = &mmap[start..end];

            // 高速化: 64bit単位でチェック
            let ptr = slice.as_ptr() as *const u64;
            let len_u64 = slice.len() / 8;
            let has_data = unsafe {
                let slice_u64 = std::slice::from_raw_parts(ptr, len_u64);
                slice_u64.iter().any(|&x| x != 0)
            };

            // 端数チェック
            let has_data_tail = if !has_data {
                slice[len_u64 * 8..].iter().any(|&x| x != 0)
            } else {
                true
            };

            if has_data || has_data_tail { '#' } else { '.' }
        })
        .collect();

    // 表示 (50文字で改行)
    for chunk in map.chunks(50) {
        let s: String = chunk.iter().collect();
        println!("{}", s);
    }

    // 統計
    let zero_blocks = map.iter().filter(|&&c| c == '.').count();
    let data_blocks = map.iter().filter(|&&c| c == '#').count();
    println!(
        "\nData Blocks: {} ({:.1}%)",
        data_blocks,
        data_blocks as f64 / num_blocks as f64 * 100.0
    );
    println!(
        "Zero Blocks: {} ({:.1}%)",
        zero_blocks,
        zero_blocks as f64 / num_blocks as f64 * 100.0
    );

    Ok(())
}
