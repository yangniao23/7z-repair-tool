#!/usr/bin/env python3
import py7zr
import os
import sys

file_path = '/home/ksmt/repair/旧画像.7z'
output_dir = '/home/ksmt/repair/extracted'

# 出力ディレクトリを作成
os.makedirs(output_dir, exist_ok=True)

print(f"ファイル: {file_path}")
print(f"出力先: {output_dir}")
print()

try:
    print("アーカイブを開いています...")
    with py7zr.SevenZipFile(file_path, 'r') as archive:
        print("ファイル一覧:")
        all_names = archive.getnames()
        for name in all_names[:20]:  # 最初の20個を表示
            print(f"  - {name}")
        if len(all_names) > 20:
            print(f"  ... 他 {len(all_names) - 20} 個")
        print()
        
        print(f"合計 {len(all_names)} 個のファイル")
        print("展開を開始します...")
        archive.extractall(path=output_dir)
        print("✓ 展開完了!")
        
except Exception as e:
    print(f"✗ エラーが発生しました")
    print(f"  {type(e).__name__}: {e}")
    sys.exit(1)

# 抽出結果を確認
print()
print("抽出されたファイル:")
for root, dirs, files in os.walk(output_dir):
    for file in files:
        filepath = os.path.join(root, file)
        size = os.path.getsize(filepath)
        rel_path = os.path.relpath(filepath, output_dir)
        print(f"  {rel_path}: {size:,} bytes")
