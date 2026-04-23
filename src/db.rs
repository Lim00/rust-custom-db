use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::errors::DbError;
use crate::memtable::MemTable;
use crate::wal::{Wal, WalRecord};

use crate::sstable::SsTable; // SsTable 가져오기

/// 간단한 DB 구조체
pub struct SimpleDb {
    pub wal: Wal,
    pub memtable: MemTable,
    pub memtable_threshold: usize,

    // 디스크로 내려간 SsTable 객체들을 보관하는 리스트
    pub sstables: Vec<SsTable>,
}

impl SimpleDb {
    /// DB 열기: wal 재생으로 memtable 복원
    pub fn open(path: impl AsRef<Path>, memtable_threshold: usize) -> Result<Self, DbError> {
        let dir = path.as_ref();
        fs::create_dir_all(dir)?;
        let wal_path = dir.join("wal.log");
        let wal = Wal::open(&wal_path)?;
        let mut memtable = MemTable::new();
        let records = wal.replay()?;
        memtable.apply_wal_records(records);
        Ok(SimpleDb {
            wal,
            memtable,
            memtable_threshold,
            sstables: Vec::new(), // 초기엔 빈 리스트로 시작
        })
    }

    /// put: WAL append -> memtable update 순서 보장
    pub fn put(&mut self, key: Vec<u8>, value: Vec<u8>) -> Result<(), DbError> {
        let rec = WalRecord::Put(key.clone(), value.clone());
        self.wal.append(&rec)?;
        self.memtable.put(key, value);
        if self.memtable.estimated_size() >= self.memtable_threshold {
            self.flush()?;
        }
        Ok(())
    }

    /// get: memtable에서만 조회하는 간단한 구현
    pub fn get(&self, key: &[u8]) -> Result<Vec<u8>, DbError> {
        // 1. 가장 최신인 MemTable을 먼저 확인
        if let Some(v) = self.memtable.get(key) {
            return Ok(v.clone());
        }

        // 2. 추가: MemTable에 없으면 디스크(SsTable) 탐색
        // 가장 최근에 플러시된 파일 (배열의 끝)부터 역순으로 탐색
        for sst in self.sstables.iter().rev() {
            // sstable.get() 호출
            // Refrence!: sstable의 get이 반환하는 에러를 DbError로 변환하는 처리가 필요할 수 있음
            if let Ok(Some(v)) = sst.get(key) {
                return Ok(v);
            }
        }

        // 디스크까지 다 탐색했는대 없으면 에러 반환
        Err(DbError::NotFound)
    }

    /// delete: WAL에 delete 기록 후 memtable에서 제거
    pub fn delete(&mut self, key: Vec<u8>) -> Result<(), DbError> {
        let rec = WalRecord::Delete(key.clone());
        self.wal.append(&rec)?;
        self.memtable.delete(&key);
        Ok(())
    }

    /// flush: memtable을 간단한 dump 파일로 저장하고 WAL을 롤오버
    fn flush(&mut self) -> Result<(), DbError> {
        // data 디렉터리 생성
        fs::create_dir_all("data")?;

        // 파일명으로 간단한 timestamp 사용
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let sst_path = format!("data/sst-{}.sst", ts);

        // SsTable 모듈에 MemTable의 데이터(map)를 넘겨서 디스크에 굽게 명령
        let new_sst = SsTable::flush_from_memtable(&self.memtable.map, &sst_path)
            .map_err(|e| DbError::Io(e))?;

        // 만들어진 SsTable을 리스트에 추가하여 DB가 관리하게끔 함
        self.sstables.push(new_sst);

        // WAL 롤오버
        let wal_path = self.wal.path.clone();
        fs::remove_file(&wal_path)?;
        self.wal = Wal::open(&wal_path)?;

        // memtable 초기화
        self.memtable = MemTable::new();

        Ok(())

        // let mut f = File::create(&sst_path)?;
        // for (k, v) in &self.memtable.map {
        //     f.write_all(&(k.len() as u64).to_le_bytes())?;
        //     f.write_all(k)?;
        //     f.write_all(&(v.len() as u64).to_le_bytes())?;
        //     f.write_all(v)?;
        // }
        // f.sync_all()?;
        // // WAL 롤오버: 기존 파일 삭제 후 새로 열기
        // let wal_path = self.wal.path.clone();
        // fs::remove_file(&wal_path)?;
        // self.wal = Wal::open(&wal_path)?;
        // // memtable 초기화
        // self.memtable = MemTable::new();
        // Ok(())
    }
}
