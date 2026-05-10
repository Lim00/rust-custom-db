use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;
use std::sync::{Arc, RwLock, mpsc};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::errors::DbError;
use crate::memtable::MemTable;
use crate::sstable::SsTable;
use crate::wal::{Wal, WalRecord};

// 🌟 1. 백그라운드 스레드에게 던질 '명령서(Message)' 정의
pub enum DbTask {
    /// 꽉 찬 MemTable 데이터를 통째로 넘겨서 파일로 구워달라는 명령
    Flush {
        memtable_data: BTreeMap<Vec<u8>, Vec<u8>>,
        sst_path: String,
    },
    /// (이후 구현) 디스크의 파편화된 SSTable들을 합치라는 명령
    Compact,
}

pub struct SimpleDb {
    pub wal: Wal,
    pub memtable: MemTable,
    pub memtable_threshold: usize,

    // 🌟 2. 메인 스레드(읽기)와 백그라운드(쓰기)가 공유하는 디스크 상태 리스트
    pub sstables: Arc<RwLock<Vec<SsTable>>>,

    // 🌟 3. 백그라운드 스레드에 명령을 내리는 송신기 (리모컨)
    tx: mpsc::Sender<DbTask>,
}

impl SimpleDb {
    pub fn open(path: impl AsRef<Path>, memtable_threshold: usize) -> Result<Self, DbError> {
        let dir = path.as_ref();
        fs::create_dir_all(dir).map_err(DbError::Io)?;
        let wal_path = dir.join("wal.log");
        let wal = Wal::open(&wal_path)?;
        let mut memtable = MemTable::new();
        // wal replay 등 생략 (기존과 동일)

        // 공유 리스트 생성
        let sstables = Arc::new(RwLock::new(Vec::new()));

        // 🌟 4. mpsc 채널 생성 및 백그라운드 워커 스레드 가동
        let (tx, rx) = mpsc::channel();
        let sstables_clone = Arc::clone(&sstables);

        thread::spawn(move || {
            println!("[Background 워커] 구동 시작!");
            // rx.recv()는 메인 스레드에서 메시지(tx)가 올 때까지 대기합니다.
            for task in rx {
                match task {
                    DbTask::Flush {
                        memtable_data,
                        sst_path,
                    } => {
                        println!("[Background 워커] Flush 명령 수신: {}", sst_path);

                        // 디스크에 무거운 I/O 작업 수행 (메인 스레드는 기다리지 않음!)
                        match SsTable::flush_from_memtable(&memtable_data, &sst_path) {
                            Ok(new_sst) => {
                                // 🌟 5. 새 파일이 다 구워지면, 잠깐 Write Lock을 걸고 리스트에 추가
                                let mut sst_list = sstables_clone.write().unwrap();
                                sst_list.push(new_sst);
                                println!("[Background 워커] 디스크 기록 및 목록 업데이트 완료!");
                            }
                            Err(e) => eprintln!("[Background 워커] Flush 실패: {:?}", e),
                        }
                    }
                    DbTask::Compact => {
                        println!("[Background 워커] Compaction 명령 수신 (곧 구현 예정!)");
                        // 3주 차 핵심 로직이 들어갈 자리
                    }
                }
            }
        });

        Ok(SimpleDb {
            wal,
            memtable,
            memtable_threshold,
            sstables,
            tx, // 구조체에 리모컨 보관
        })
    }

    pub fn put(&mut self, key: Vec<u8>, value: Vec<u8>) -> Result<(), DbError> {
        // WAL 쓰기 및 MemTable 삽입 (기존과 동일)
        let rec = WalRecord::Put(key.clone(), value.clone());
        self.wal.append(&rec)?;
        self.memtable.put(key, value);

        if self.memtable.estimated_size() >= self.memtable_threshold {
            self.flush()?;
        }
        Ok(())
    }

    pub fn get(&self, key: &[u8]) -> Result<Vec<u8>, DbError> {
        if let Some(v) = self.memtable.get(key) {
            if v.is_empty() {
                return Err(DbError::NotFound);
            }
            return Ok(v.clone());
        }

        // 🌟 6. 공유 상태에서 Read Lock을 걸고 안전하게 디스크 목록 조회
        let sst_list = self.sstables.read().unwrap();
        for sst in sst_list.iter().rev() {
            if let Ok(Some(v)) = sst.get(key) {
                if v.is_empty() {
                    return Err(DbError::NotFound);
                }
                return Ok(v);
            }
        }
        Err(DbError::NotFound)
    }

    fn flush(&mut self) -> Result<(), DbError> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros();
        let sst_path = format!("data/sst-{}.sst", ts);
        fs::create_dir_all("data").map_err(DbError::Io)?;

        // 🌟 7. 가장 우아한 부분: MemTable의 '데이터만' 쏙 빼서(Clone/Move) 채널로 던집니다.
        let memtable_data = self.memtable.map.clone(); // BTreeMap 복사 (Move를 위한 깊은 복사)

        // 백그라운드에 일거리를 던지고 메인 스레드는 즉시 다음 줄로 넘어갑니다!
        self.tx
            .send(DbTask::Flush {
                memtable_data,
                sst_path,
            })
            .unwrap();

        // WAL 롤오버 및 새로운 빈 MemTable 장착 (기존과 동일)
        let wal_path = self.wal.path.clone();
        fs::remove_file(&wal_path).map_err(DbError::Io)?;
        self.wal = Wal::open(&wal_path)?;
        self.memtable = MemTable::new();

        Ok(())
    }
}
