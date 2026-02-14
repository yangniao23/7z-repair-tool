pub struct DecodedFile {
    pub kind: &'static str,
    pub data: Vec<u8>,
}

pub trait FileDecoder: Send + Sync {
    fn kind(&self) -> &'static str;
    fn scan(&self, data: &[u8]) -> Vec<DecodedFile>;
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

    pub fn scan_all(&self, data: &[u8]) -> Vec<DecodedFile> {
        let mut results = Vec::new();
        for decoder in &self.decoders {
            results.extend(decoder.scan(data));
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::{DecodedFile, DecoderRegistry, FileDecoder};

    struct DummyDecoder;

    impl FileDecoder for DummyDecoder {
        fn kind(&self) -> &'static str {
            "dummy"
        }

        fn scan(&self, _data: &[u8]) -> Vec<DecodedFile> {
            vec![DecodedFile {
                kind: "dummy",
                data: vec![1, 2, 3],
            }]
        }
    }

    #[test]
    fn registry_collects_results() {
        let registry = DecoderRegistry::new().register(Box::new(DummyDecoder));
        let results = registry.scan_all(&[0u8; 4]);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].kind, "dummy");
        assert_eq!(results[0].data, vec![1, 2, 3]);
    }
}
