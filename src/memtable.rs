use crate::wal::WalRecord;
use std::collections::BTreeMap;

/// 메모리 테이블
pub struct MemTable {
    pub map: BTreeMap<Vec<u8>, Vec<u8>>,
    size_bytes: usize,
}

impl MemTable {
    pub fn new() -> Self {
        MemTable {
            map: BTreeMap::new(),
            size_bytes: 0,
        }
    }

    pub fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        let prev = self.map.insert(key.clone(), value.clone());
        if let Some(old) = prev {
            self.size_bytes = self.size_bytes - old.len() + value.len();
        } else {
            self.size_bytes += key.len() + value.len();
        }
    }

    pub fn get(&self, key: &[u8]) -> Option<&Vec<u8>> {
        self.map.get(key)
    }

    pub fn delete(&mut self, key: &[u8]) -> Option<Vec<u8>> {
        if let Some(v) = self.map.remove(key) {
            self.size_bytes -= key.len() + v.len();
            Some(v)
        } else {
            None
        }
    }

    pub fn estimated_size(&self) -> usize {
        self.size_bytes
    }

    pub fn apply_wal_records(&mut self, records: Vec<WalRecord>) {
        for rec in records {
            match rec {
                WalRecord::Put(k, v) => self.put(k, v),
                WalRecord::Delete(k) => {
                    let _ = self.delete(&k);
                }
            }
        }
    }
}
