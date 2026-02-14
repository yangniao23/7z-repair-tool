use crate::file::{DecodedFile, FileDecoder, FileKind};

pub struct WavScanner;

impl WavScanner {
    pub fn new() -> Self {
        Self
    }
}

impl FileDecoder for WavScanner {
    fn kind(&self) -> FileKind {
        FileKind::Wav
    }

    fn scan(&self, data: &[u8]) -> Vec<DecodedFile> {
        let mut results = Vec::new();
        let mut pos = 0;

        while pos + 12 <= data.len() {
            // Search for "RIFF"
            if &data[pos..pos + 4] == b"RIFF" {
                // Read RIFF size (little-endian)
                let riff_size = u32::from_le_bytes([
                    data[pos + 4],
                    data[pos + 5],
                    data[pos + 6],
                    data[pos + 7],
                ]) as usize;

                // Check for "WAVE" type
                if pos + 12 <= data.len() && &data[pos + 8..pos + 12] == b"WAVE" {
                    let total_size = 8 + riff_size;
                    let end = (pos + total_size).min(data.len());
                    
                    results.push(DecodedFile {
                        kind: FileKind::Wav,
                        data: data[pos..end].to_vec(),
                    });
                    
                    pos = end;
                    continue;
                }
            }
            pos += 1;
        }

        results
    }

    fn generate_filename(&self, _data: &[u8], id: usize) -> String {
        // WAV files in this context often don't have easy-to-parse timestamps in header
        // but we can try to use ID
        format!("audio_{:06}", id)
    }
}
