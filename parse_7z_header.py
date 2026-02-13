#!/usr/bin/env python3
import struct
import sys

def parse_7z_header(filename):
    with open(filename, 'rb') as f:
        # Signature (6 bytes)
        sig = f.read(6)
        print(f"Signature: {sig.hex()}")
        
        if sig != b'\x37\x7a\xbc\xaf\x27\x1c':
            print("ERROR: Not a 7z file!")
            return
        
        # Version (2 bytes)
        major, minor = struct.unpack('<BB', f.read(2))
        print(f"Version: {major}.{minor}")
        
        # Start Header CRC (4 bytes)
        start_header_crc = struct.unpack('<I', f.read(4))[0]
        print(f"Start Header CRC: 0x{start_header_crc:08x}")
        
        # Next Header Offset (8 bytes)
        next_header_offset = struct.unpack('<Q', f.read(8))[0]
        print(f"Next Header Offset: {next_header_offset} (0x{next_header_offset:x})")
        
        # Next Header Size (8 bytes)
        next_header_size = struct.unpack('<Q', f.read(8))[0]
        print(f"Next Header Size: {next_header_size} (0x{next_header_size:x})")
        
        # Next Header CRC (4 bytes)
        next_header_crc = struct.unpack('<I', f.read(4))[0]
        print(f"Next Header CRC: 0x{next_header_crc:08x}")
        
        print()
        print(f"Data starts at: 0x20 (32)")
        print(f"Next header at: 0x{32 + next_header_offset:x} ({32 + next_header_offset})")
        
        # Try to seek to next header
        try:
            f.seek(32 + next_header_offset)
            print(f"\nNext header first 64 bytes:")
            next_header_data = f.read(64)
            for i in range(0, min(64, len(next_header_data)), 16):
                hex_str = ' '.join(f'{b:02x}' for b in next_header_data[i:i+16])
                ascii_str = ''.join(chr(b) if 32 <= b < 127 else '.' for b in next_header_data[i:i+16])
                print(f"  {i:04x}: {hex_str:<48} {ascii_str}")
        except Exception as e:
            print(f"\nERROR seeking to next header: {e}")
            print("(Headers are probably corrupted)")

if __name__ == '__main__':
    parse_7z_header('/home/ksmt/repair/旧画像.7z')
