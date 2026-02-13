#!/usr/bin/env python3
import lzma
import sys

def try_decompress_from_offset(filename, offset, max_output=500*1024*1024):
    """指定されたオフセットからLZMA/XZ展開を試みる"""
    print(f"オフセット {offset} (0x{offset:x}) から展開を試みます...")
    
    with open(filename, 'rb') as f:
        f.seek(offset)
        data = f.read(100 * 1024 * 1024)  # 最初の100MB読み取り
        
        print(f"読み取りデータ: {len(data)} bytes")
        print(f"最初の32バイト: {data[:32].hex()}")
        
        # Try XZ format
        try:
            print("\nXZ形式で展開を試みます...")
            decompressor = lzma.LZMADecompressor(format=lzma.FORMAT_XZ)
            result = decompressor.decompress(data, max_length=max_output)
            print(f"✓ 成功！展開データ: {len(result)} bytes")
            return result
        except Exception as e:
            print(f"  XZ形式失敗: {e}")
        
        # Try ALONE format (raw LZMA with header)
        try:
            print("\nALONE形式（生LZMA）で展開を試みます...")
            decompressor = lzma.LZMADecompressor(format=lzma.FORMAT_ALONE)
            result = decompressor.decompress(data, max_length=max_output)
            print(f"✓ 成功！展開データ: {len(result)} bytes")
            return result
        except Exception as e:
            print(f"  ALONE形式失敗: {e}")
        
        # Try AUTO format
        try:
            print("\nAUTO形式で展開を試みます...")
            decompressor = lzma.LZMADecompressor(format=lzma.FORMAT_AUTO)
            result = decompressor.decompress(data, max_length=max_output)
            print(f"✓ 成功！展開データ: {len(result)} bytes")
            return result
        except Exception as e:
            print(f"  AUTO形式失敗: {e}")
        
        # Try RAW format (need to specify filters)
        try:
            print("\nRAW形式で展開を試みます（デフォルトフィルター）...")
            # LZMA properties from offset 0x24
            props_byte = data[4]  # At offset 0x24, but data starts at 0x20, so data[4]
            lc = props_byte % 9
            remainder = props_byte // 9
            lp = remainder % 5
            pb = remainder // 5
            dict_size = int.from_bytes(data[5:9], 'little')
            
            print(f"  LZMA プロパティ: lc={lc}, lp={lp}, pb={pb}, dict_size={dict_size}")
            
            filters = [
                {"id": lzma.FILTER_LZMA1, "lc": lc, "lp": lp, "pb": pb, "dict_size": dict_size}
            ]
            decompressor = lzma.LZMADecompressor(format=lzma.FORMAT_RAW, filters=filters)
            result = decompressor.decompress(data[13:], max_length=max_output)  # Skip 13-byte header
            print(f"✓ 成功！展開データ: {len(result)} bytes")
            return result
        except Exception as e:
            print(f"  RAW形式失敗: {e}")
        
    print("\n✗ すべての展開方法が失敗しました")
    return None

def search_signatures_in_data(data, output_prefix):
    """展開されたデータ内でファイルシグネチャを検索"""
    signatures = {
        'JPEG': (b'\xff\xd8\xff', b'\xff\xd9'),
        'PNG': (b'\x89PNG\r\n\x1a\n', b'IEND\xae\x42\x60\x82'),
        'MOV': (b'\x00\x00\x00\x14ftypqt  ', None),
    }
    
    found_files = []
    
    for name, (start_sig, end_sig) in signatures.items():
        pos = 0
        count = 0
        
        while True:
            start_pos = data.find(start_sig, pos)
            if start_pos == -1:
                break
            
            if end_sig:
                end_pos = data.find(end_sig, start_pos + len(start_sig))
                if end_pos != -1:
                    end_pos += len(end_sig)
                else:
                    # エンドマーカーが見つからない場合は、適当なサイズで切り取る
                    end_pos = min(start_pos + 10 * 1024 * 1024, len(data))
            else:
                end_pos = min(start_pos + 50 * 1024 * 1024, len(data))
            
            file_data = data[start_pos:end_pos]
            if len(file_data) > 1000:  # 最小サイズ
                filename = f"{output_prefix}_{name.lower()}_{count:04d}.{name.lower()}"
                with open(filename, 'wb') as f:
                    f.write(file_data)
                print(f"  ✓ {name} @ {start_pos}: {filename} ({len(file_data)} bytes)")
                found_files.append(filename)
                count += 1
            
            pos = end_pos if end_pos > start_pos else start_pos + len(start_sig)
    
    return found_files

if __name__ == '__main__':
    filename = '/home/ksmt/repair/旧画像.7z'
    
    # Try decompressing from offset 0x20 (32) where data starts
    decompressed = try_decompress_from_offset(filename, 0x20)
    
    if decompressed:
        print(f"\n展開されたデータから画像を抽出中...")
        print(f"展開データサイズ: {len(decompressed)} bytes ({len(decompressed) / 1024 / 1024:.2f} MB)")
        
        # Save first part for inspection
        with open('/home/ksmt/repair/decompressed_sample.bin', 'wb') as f:
            f.write(decompressed[:10*1024*1024])  # First 10MB
        print(f"サンプル保存: decompressed_sample.bin (最初の10MB)")
        
        # Search for files
        found = search_signatures_in_data(decompressed, 'extracted')
        print(f"\n合計 {len(found)} 個のファイルを抽出しました")
    else:
        print("\n展開に失敗しました")
