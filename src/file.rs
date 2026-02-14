#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Jpeg,
    Mov,
    Wav,
    Unknown,
}

impl FileKind {
    pub fn extension(self) -> &'static str {
        match self {
            FileKind::Jpeg => "jpg",
            FileKind::Mov => "mov",
            FileKind::Wav => "wav",
            FileKind::Unknown => "bin",
        }
    }
}

pub struct DecodedFile {
    pub kind: FileKind,
    pub data: Vec<u8>,
}

pub trait FileDecoder: Send + Sync {
    fn kind(&self) -> FileKind;
    fn scan(&self, data: &[u8]) -> Vec<DecodedFile>;
    fn generate_filename(&self, data: &[u8], id: usize) -> String;
}

pub struct DecoderRegistry {
    decoders: Vec<Box<dyn FileDecoder>>,
}

impl DecoderRegistry {
    pub fn new() -> Self {
        Self {
            decoders: Vec::new(),
        }
    }

    pub fn register(mut self, decoder: Box<dyn FileDecoder>) -> Self {
        self.decoders.push(decoder);
        self
    }

    pub fn scan_all<F>(&self, data: &[u8], mut sink: F)
    where
        F: FnMut(DecodedFile),
    {
        for decoder in &self.decoders {
            for file in decoder.scan(data) {
                sink(file);
            }
        }
    }

    pub fn get_decoder_by_kind(&self, kind: FileKind) -> Option<&dyn FileDecoder> {
        self.decoders
            .iter()
            .find(|d| d.kind() == kind)
            .map(|d| d.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::{DecodedFile, DecoderRegistry, FileDecoder, FileKind};

    struct DummyDecoder;

    impl FileDecoder for DummyDecoder {
        fn kind(&self) -> FileKind {
            FileKind::Unknown
        }

        fn scan(&self, _data: &[u8]) -> Vec<DecodedFile> {
            vec![DecodedFile {
                kind: FileKind::Unknown,
                data: vec![1, 2, 3],
            }]
        }

        fn generate_filename(&self, _data: &[u8], id: usize) -> String {
            format!("unknown_{:06}", id)
        }
    }

    #[test]
    fn registry_collects_results() {
        let registry = DecoderRegistry::new().register(Box::new(DummyDecoder));
        let mut results = Vec::new();
        registry.scan_all(&[0u8; 4], |file| results.push(file));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].kind, FileKind::Unknown);
        assert_eq!(results[0].data, vec![1, 2, 3]);
    }
}
