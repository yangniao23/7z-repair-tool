#!/usr/bin/env python3
"""
複数の分析・修復方法を試みる
"""
import subprocess
import os

file_path = '/home/ksmt/repair/旧画像.7z'
output_dir = '/home/ksmt/repair/extracted'

print("7zファイル修復スクリプト")
print("=" * 60)

# 方法1: 7z x コマンドのテスト（詳細なバージョン）
print("\n[方法1] 7z コマンドで展開を試みる（詳細モード）")
print("-" * 60)
result = subprocess.run(
    ['7z', 'x', '-r', '-v', file_path],
    capture_output=False,
    cwd='/home/ksmt/repair',
    timeout=300
)
print(f"終了コード: {result.returncode}")
