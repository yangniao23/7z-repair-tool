#!/usr/bin/env python3
import os
from collections import Counter

recovered_dir = '/home/ksmt/repair/recovered_images'

files = os.listdir(recovered_dir)
total_files = len(files)

# 拡張子別にカウント
extensions = Counter()
total_size = 0

for file in files:
    if '.' in file:
        ext = file.split('.')[-1]
        extensions[ext] += 1
    
    file_path = os.path.join(recovered_dir, file)
    if os.path.isfile(file_path):
        total_size += os.path.getsize(file_path)

print("=" * 60)
print("破損7zファイルからの画像抽出 - 完了レポート")
print("=" * 60)
print(f"\n✓ 合計抽出ファイル数: {total_files:,} 個")
print(f"✓ 合計サイズ: {total_size / (1024**3):.2f} GB ({total_size:,} bytes)")
print(f"\n拡張子別ファイル数:")
for ext, count in extensions.most_common():
    percentage = (count / total_files) * 100
    print(f"  {ext:10s}: {count:6,} 個 ({percentage:5.1f}%)")

print("\n" + "=" * 60)
print("出力先: /home/ksmt/repair/recovered_images")
print("=" * 60)
