#!/usr/bin/env python3
import struct
import os

file_path = '/home/ksmt/repair/旧画像.7z'

print("7zファイル構造分析")
print("=" * 50)

with open(file_path, 'rb') as f:
    # ヘッダを読む
    signature = f.read(6)
    print(f"シグネチャ: {signature.hex()} ({signature})")
    
    if signature != b'7z\xbc\xaf\x27\x1c':
        print("警告: 無効な7zシグネチャ")
    
    # バージョン
    version = f.read(2)
    print(f"バージョン: {version.hex()}")
    
    # ヘッダーレコードを読む
    f.seek(0, 2)
    file_size = f.tell()
    print(f"\nファイルサイズ: {file_size:,} bytes ({file_size / (1024**3):.2f} GB)")
    
# 別のアプローチ: ファイルの後ろから7zエンドマーカーを検索
print("\n7z終了マーカー検索中...")
block_size = 1024 * 1024  # 1MBずつ読む

with open(file_path, 'rb') as f:
    # ファイルの後ろから検索
    f.seek(0, 2)
    file_size = f.tell()
    
    # 後ろから100MBまで検索
    search_start = max(0, file_size - 100 * 1024 * 1024)
    f.seek(search_start)
    
    data = f.read()
    print(f"後ろから{len(data):,}バイトを検索中...")
    
    # 7zの特定のバイトパターンを検索
    markers = [b'7z', b'\x00\x00\x00', b'\xff\xff']
    
    for marker in markers:
        positions = []
        search_pos = 0
        while True:
            pos = data.find(marker, search_pos)
            if pos == -1:
                break
            positions.append(search_start + pos)
            search_pos = pos + 1
        
        if positions:
            print(f"\nマーカー {marker.hex()} 見つかった位置:")
            for p in positions[-5:]:  # 最後の5つを表示
                print(f"  オフセット: {p:,} (ファイル末尾から {file_size - p:,} bytes)")

# ファイルの先頭からの詳細な構造を確認
print("\n\n前半部分の構造を詳細分析:")
print("=" * 50)

with open(file_path, 'rb') as f:
    # 最初の512バイトをダンプ
    data = f.read(512)
    for i in range(0, min(len(data), 256), 16):
        hex_part = ' '.join(f'{b:02x}' for b in data[i:i+16])
        ascii_part = ''.join(chr(b) if 32 <= b < 127 else '.' for b in data[i:i+16])
        print(f'{i:04x}: {hex_part:<48} {ascii_part}')
