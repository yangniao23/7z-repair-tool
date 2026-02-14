import os

# ==========================================
# 設定: 「あの日の事故」再現パラメータ
# ==========================================
INPUT_FILE = "original.7z"       # 正常なファイル
OUTPUT_FILE = "broken_test.7z"   # 生成される破損ファイル

# 削除するサイズ (48バイト)
# ※ 小さなアーカイブの End Header は30~80バイト程度なので、
#    これを削れば確実に「ヘッダだけ」が飛びます。
CUT_BYTES = 128

# 事故現場に残されていた「亡霊シグネチャ」
GHOST_SIGNATURE = b'\x37\x7A\xBC\xAF\x27\x1C\x00\x04'
PADDING_SIZE = CUT_BYTES - len(GHOST_SIGNATURE)  # 48バイトにするためのゼロ埋めサイズ

def main():
    if not os.path.exists(INPUT_FILE):
        print(f"エラー: {INPUT_FILE} が見つかりません。")
        return

    original_size = os.path.getsize(INPUT_FILE)
    
    # 安全装置: ファイルが小さすぎる場合
    if original_size < CUT_BYTES:
        print("エラー: ファイルが小さすぎて48バイト削れません。")
        return

    cut_point = original_size - CUT_BYTES
    final_size = cut_point + len(GHOST_SIGNATURE) + PADDING_SIZE

    print(f"オリジナル: {original_size} bytes")
    print(f"削除サイズ: -{CUT_BYTES} bytes")
    print(f"有効データ: {cut_point} bytes (ここまでが正常)")
    print(f"混入データ: +8 bytes (Ghost Signature)")
    print(f"ゼロ埋め:   +{PADDING_SIZE} bytes")
    print(f"------------------------------------------------")

    with open(INPUT_FILE, "rb") as fin:
        # 有効データを読み込む
        valid_data = fin.read(cut_point)
        
    with open(OUTPUT_FILE, "wb") as fout:
        # 1. 正常なデータ（ヘッダ直前まで）
        fout.write(valid_data)
        
        # 2. 偽のシグネチャ（事故の痕跡）
        fout.write(GHOST_SIGNATURE)
        
        # 3. ゼロ埋め（空虚な領域）
        fout.write(b'\x00' * PADDING_SIZE)

    print(f"生成完了: {OUTPUT_FILE} ({os.path.getsize(OUTPUT_FILE)} bytes)")
    print("hexdumpで末尾を確認してください。")

if __name__ == "__main__":
    main()