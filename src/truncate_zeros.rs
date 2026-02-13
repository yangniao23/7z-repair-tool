use std::env;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("使い方: {} <7zファイルパス>", args[0]);
        eprintln!("例: {} 旧画像.7z", args[0]);
        std::process::exit(1);
    }

    let input_path = &args[1];

    if !Path::new(input_path).exists() {
        eprintln!("エラー: ファイルが見つかりません: {}", input_path);
        std::process::exit(1);
    }

    println!("ファイルを読み込んでいます: {}", input_path);

    // ファイルを読み込む
    let mut file = File::open(input_path)?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;

    let original_size = data.len();
    println!("元のファイルサイズ: {} バイト", original_size);

    // 末尾から00バイトをカウント
    let mut trailing_zeros = 0;
    for i in (0..data.len()).rev() {
        if data[i] == 0x00 {
            trailing_zeros += 1;
        } else {
            break;
        }
    }

    if trailing_zeros == 0 {
        println!("末尾に00バイトはありません。処理は必要ありません。");
        return Ok(());
    }

    println!("末尾の連続する00バイト: {} バイト", trailing_zeros);
    println!("削除後のサイズ: {} バイト", original_size - trailing_zeros);

    // 新しいファイル名を生成
    let output_path = if input_path.ends_with(".7z") {
        input_path.replace(".7z", "_truncated.7z")
    } else {
        format!("{}_truncated", input_path)
    };

    println!("新しいファイルに書き込んでいます: {}", output_path);

    // 00バイトを削除したデータを新しいファイルに書き込む
    let new_size = original_size - trailing_zeros;
    let mut output_file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&output_path)?;

    output_file.write_all(&data[..new_size])?;

    println!("\n完了!");
    println!("元のファイル: {} ({} バイト)", input_path, original_size);
    println!("新しいファイル: {} ({} バイト)", output_path, new_size);
    println!("削除された00バイト: {} バイト", trailing_zeros);

    // 末尾付近の情報を表示
    println!("\n末尾付近のバイト (削除前):");
    let start = if original_size > 64 {
        original_size - 64
    } else {
        0
    };
    for i in (start..original_size).step_by(16) {
        let end = std::cmp::min(i + 16, original_size);
        print!("{:08x}: ", i);
        for j in i..end {
            print!("{:02x} ", data[j]);
        }
        println!();
    }

    println!("\n末尾付近のバイト (削除後):");
    let start = if new_size > 64 { new_size - 64 } else { 0 };
    for i in (start..new_size).step_by(16) {
        let end = std::cmp::min(i + 16, new_size);
        print!("{:08x}: ", i);
        for j in i..end {
            print!("{:02x} ", data[j]);
        }
        println!();
    }

    Ok(())
}
