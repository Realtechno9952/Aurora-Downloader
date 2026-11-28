//! Progress reporting (placeholder for Phase 4).

pub struct ProgressReporter;
impl ProgressReporter {
    pub fn new() -> Self { Self }
    pub fn update(&self, _downloaded: u64, _total: u64) {}
    pub fn finish(&self) {}
}