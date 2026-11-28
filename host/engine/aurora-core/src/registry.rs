//! Extractor registry for managing and finding extractors.

use crate::extractor::Extractor;
use std::sync::OnceLock;

pub struct ExtractorRegistry {
    extractors: Vec<Box<dyn Extractor>>,
}

impl ExtractorRegistry {
    pub fn new() -> Self {
        Self { extractors: Vec::new() }
    }

    pub fn register<E: Extractor>(mut self, extractor: E) -> Self {
        self.extractors.push(Box::new(extractor));
        self
    }

    pub fn find(&self, url: &str) -> Option<&dyn Extractor> {
        self.extractors.iter()
            .find(|e| e.suitable(url))
            .map(|e| e.as_ref())
    }

    pub fn list(&self) -> Vec<&'static str> {
        self.extractors.iter().map(|e| e.name()).collect()
    }
}

impl Default for ExtractorRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// Global registry - initialized by the CLI
static GLOBAL_REGISTRY: OnceLock<ExtractorRegistry> = OnceLock::new();

pub fn global_registry() -> &'static ExtractorRegistry {
    GLOBAL_REGISTRY.get_or_init(|| {
        ExtractorRegistry::new()
    })
}

pub fn init_global_registry(reg: ExtractorRegistry) {
    GLOBAL_REGISTRY.set(reg).ok();
}