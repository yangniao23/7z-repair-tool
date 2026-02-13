#!/usr/bin/env python3
"""
7zファイル内から画像ファイルシグネチャを検索して抽出
"""
import os

file_path = '/home/ksmt/repair/旧画像.7z'
output_dir = '/home/ksmt/repair/recovered_images'

os.makedirs(output_dir, exist_ok=True)

# 一般的な画像ファイルのシグネチャ
SIGNATURES = {
    b'\xff\xd8\xff': 'jpg',      # JPEG
    b'\x89PNG': 'png',            # PNG
    b'GIF8': 'gif',               # GIF
    b'BM': 'bmp',                 # BMP
    b'RIFF': 'riff',              # RIFF (WAV等)
    b'\x49\x49\x2a\x00': 'tiff',  # TIFF (little-endian)
    b'\x4d\x4d\x00\x2a': 'tiff',  # TIFF (big-endian)
    b'\xff\xe0': 'jpg_alt',       # JPEG (別形式)
    b'\xff\xe1': 'jpg_exif',     # JPEG with EXIF
}

# エンドマーカー（各形式のファイルの最後）
EOF_MARKERS = {
    'jpg': [b'\xff\xd9'],         # JPEG EOF
    'png': [b'\x49\x45\x4e\x44\xae\x42\x60\x82'],  # PNG EOF (IEND chunk)
    'gif': [b'\x3b', b'\x00\x3b'],  # GIF EOF
}

print(f"ファイルスキャン開始: {file_path}")
print(f"ファイルサイズ: {os.path.getsize(file_path):,} bytes\n")

file_size = os.path.getsize(file_path)
chunk_size = 1024 * 1024 * 10  # 10MB チャンク
recovered_count = 0

print("画像シグネチャ検索中...\n")

with open(file_path, 'rb') as f:
    offset = 0
    buffer = b''
    
    while True:
        chunk = f.read(chunk_size)
        if not chunk:
            # ファイル終了、最後のバッファを処理
            if buffer:
                # バッファ内のシグネチャを検索
                for sig, fmt in SIGNATURES.items():
                    pos = buffer.find(sig)
                    if pos != -1:
                        print(f"\n  → {fmt.upper()} シグネチャ見つかり @ オフセット: {offset - len(buffer) + pos:,}")
            break
        
        # 前のバッファとマージ（境界でシグネチャが分割されるのを防ぐ）
        if buffer:
            buffer = buffer[-(len(max(SIGNATURES.keys())) - 1):] + chunk
        else:
            buffer = chunk
        
        # シグネチャを検索
        search_start = 0
        while True:
            found = False
            for sig, fmt in SIGNATURES.items():
                pos = buffer.find(sig, search_start)
                if pos != -1 and (not found or pos < best_pos):
                    best_sig = sig
                    best_fmt = fmt
                    best_pos = pos
                    found = True
            
            if not found:
                break
            
            file_offset = offset - len(chunk) + best_pos
            print(f"  → {best_fmt.upper()} シグネチャ見つかり @ オフセット: {file_offset:,}")
            
            # 簡単なEOFマーカー検索
            search_chunk = buffer[best_pos + 4:]
            
            if best_fmt.startswith('jpg'):
                # JPEGの場合、次のJPEGマーカーまたはファイル終了まで
                eof_markers = [b'\xff\xd9', b'\xff\xd8']
                eof_pos = len(search_chunk)
                for marker in eof_markers:
                    m_pos = search_chunk.find(marker)
                    if m_pos != -1 and m_pos < eof_pos:
                        eof_pos = m_pos + len(marker)
                
                img_data = buffer[best_pos:best_pos + 4 + min(eof_pos, 1000000)]  # 最大1MB
            else:
                # デフォルト: 簡単な推定（1～10MB）
                img_data = buffer[best_pos:best_pos + min(len(search_chunk), 10000000)]
            
            output_file = f'{output_dir}/recovered_{recovered_count:04d}.{best_fmt}'
            with open(output_file, 'wb') as out:
                out.write(img_data)
            
            print(f"    → ファイル保存: {output_file} ({len(img_data):,} bytes)")
            recovered_count += 1
            
            search_start = best_pos + 4
        
        offset += len(chunk)
        
        # 進捗表示
        if offset % (100 * 1024 * 1024) == 0:
            progress = (offset / file_size) * 100
            print(f"進捗: {progress:.1f}% ({offset:,} / {file_size:,} bytes)", end='\r')

print(f"\n\n{'='*60}")
print(f"スキャン完了")
print(f"復旧されたファイル数: {recovered_count}")
print(f"出力先: {output_dir}")

# 復旧されたファイル一覧
if recovered_count > 0:
    print(f"\n復旧されたファイル:")
    for file in sorted(os.listdir(output_dir)):
        filepath = os.path.join(output_dir, file)
        size = os.path.getsize(filepath)
        print(f"  - {file}: {size:,} bytes")
