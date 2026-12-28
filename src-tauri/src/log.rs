use crate::compression::CompressionRecord;
use std::path::PathBuf;

pub struct CompressionLog {
    pub records: Vec<CompressionRecord>,
    path: PathBuf,
}

impl CompressionLog {
    pub fn load(path: PathBuf) -> Self {
        let records = crate::storage::load_json(&path);
        Self { records, path }
    }

    pub fn append(&mut self, record: CompressionRecord) {
        self.records.push(record);
        let _ = self.save();
    }

    pub fn clear(&mut self) {
        self.records.clear();
        let _ = self.save();
    }

    pub fn save(&self) -> Result<(), String> {
        crate::storage::save_json(&self.path, &self.records)
    }
}
