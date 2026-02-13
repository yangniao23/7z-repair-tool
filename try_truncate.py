#!/usr/bin/env python3
"""
7zファイルを異なるサイズで切り詰めて展開を試みる
"""
import os
import subprocess
import shutil

file_path = '/home/ksmt/repair/旧画像.7z'
work_dir = '/home/ksmt/repair/recovery_attempts'

os.makedirs(work_dir, exist_ok=True)

# ファイルサイズを取得
file_size = os.path.getsize(file_path)
print(f"元のファイルサイズ: {file_size:,} bytes\n")

# 異なるサイズで試す
# 最初は大きなチャンク（5%, 10%, 25%, 50%, 75%, 90%, 95%, 99%）
percentages = [50, 75, 90, 95, 99, 100]

for percent in percentages:
    size_to_try = int(file_size * percent / 100)
    test_file = f'{work_dir}/test_{percent}percent.7z'
    
    print(f"\n[{percent}%] サイズ: {size_to_try:,} bytes")
    print("-" * 50)
    
    # ファイルをコピーして切り詰め
    shutil.copy(file_path, test_file)
    
    # ファイルサイズを修正
    with open(test_file, 'r+b') as f:
        f.truncate(size_to_try)
    
    # 展開を試みる
    extract_dir = f'{work_dir}/extracted_{percent}percent'
    os.makedirs(extract_dir, exist_ok=True)
    
    result = subprocess.run(
        ['7z', 'x', '-y', test_file],
        cwd=extract_dir,
        capture_output=True,
        timeout=60
    )
    
    # 結果を確認
    if result.returncode == 0:
        print("✓ 展開成功!")
        # ファイル一覧を表示
        for root, dirs, files in os.walk(extract_dir):
            for file in files:
                print(f"  - {file}")
    else:
        error_output = result.stderr.decode('utf-8', errors='ignore')
        if 'ERROR' in error_output or 'Error' in error_output:
            # エラー行のみ表示
            for line in error_output.split('\n'):
                if 'ERROR' in line or 'Error' in line or 'error' in line:
                    print(f"  ✗ {line.strip()}")
                    break

print("\n" + "=" * 50)
print("試行完了")
