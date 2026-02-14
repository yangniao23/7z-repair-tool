use crate::file::{DecodedFile, FileDecoder};

pub struct MovScanner;

impl MovScanner {
    pub fn new() -> Self {
        Self
    }

    fn read_u32_be(data: &[u8]) -> Option<u32> {
        if data.len() < 4 {
            return None;
        }
        Some(u32::from_be_bytes([data[0], data[1], data[2], data[3]]))
    }

    fn extract_mov_at(data: &[u8], offset: usize) -> Option<Vec<u8>> {
        if offset + 8 > data.len() {
            return None;
        }
        if &data[offset + 4..offset + 8] != b"ftyp" {
            return None;
        }

        let size = Self::read_u32_be(&data[offset..offset + 4])? as usize;
        let total = if size == 0 { data.len() - offset } else { size };
        if total < 8 || offset + total > data.len() {
            return None;
        }

        Some(data[offset..offset + total].to_vec())
    }

    fn scan_mov(data: &[u8]) -> Vec<Vec<u8>> {
        let mut results = Vec::new();
        let mut i = 0;

        while i + 8 <= data.len() {
            if &data[i + 4..i + 8] == b"ftyp" {
                if let Some(mov) = Self::extract_mov_at(data, i) {
                    results.push(mov.clone());
                    i += mov.len();
                    continue;
                }
            }
            i += 1;
        }

        results
    }
}

impl FileDecoder for MovScanner {
    fn kind(&self) -> &'static str {
        "mov"
    }

    fn scan(&self, data: &[u8]) -> Vec<DecodedFile> {
        Self::scan_mov(data)
            .into_iter()
            .map(|mov| DecodedFile { kind: "mov", data: mov })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::MovScanner;

    #[test]
    fn scan_mov_finds_ftyp_box() {
        let mut data = Vec::new();
        data.extend_from_slice(&16u32.to_be_bytes());
        data.extend_from_slice(b"ftyp");
        data.extend_from_slice(b"isom0000");
        let results = MovScanner::scan_mov(&data);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].len(), 16);
    }
}
