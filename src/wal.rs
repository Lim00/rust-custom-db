use crate::errors::DbError;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::PathBuf;

/// WAL에 기록할 레코드 타입
#[derive(Debug)]
pub enum WalRecord {
    Put(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}

impl WalRecord {
    /// 간단 직렬화: [tag u8][key_len u64][key bytes][val_len u64][val bytes]
    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        match self {
            WalRecord::Put(k, v) => {
                buf.push(1u8);
                buf.extend(&(k.len() as u64).to_le_bytes());
                buf.extend(k);
                buf.extend(&(v.len() as u64).to_le_bytes());
                buf.extend(v);
            }
            WalRecord::Delete(k) => {
                buf.push(2u8);
                buf.extend(&(k.len() as u64).to_le_bytes());
                buf.extend(k);
            }
        }
        buf
    }

    /// reader에서 다음 레코드를 읽어옵니다. EOF이면 Ok(None) 반환
    pub fn deserialize_from<R: Read>(r: &mut R) -> Result<Option<WalRecord>, DbError> {
        let mut tag = [0u8; 1];
        match r.read_exact(&mut tag) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(DbError::Io(e)),
        }

        if tag[0] == 1 {
            let mut len_buf = [0u8; 8];
            r.read_exact(&mut len_buf)?;
            let key_len = u64::from_le_bytes(len_buf) as usize;
            let mut key = vec![0u8; key_len];
            r.read_exact(&mut key)?;
            r.read_exact(&mut len_buf)?;
            let val_len = u64::from_le_bytes(len_buf) as usize;
            let mut val = vec![0u8; val_len];
            r.read_exact(&mut val)?;
            Ok(Some(WalRecord::Put(key, val)))
        } else if tag[0] == 2 {
            let mut len_buf = [0u8; 8];
            r.read_exact(&mut len_buf)?;
            let key_len = u64::from_le_bytes(len_buf) as usize;
            let mut key = vec![0u8; key_len];
            r.read_exact(&mut key)?;
            Ok(Some(WalRecord::Delete(key)))
        } else {
            Err(DbError::CorruptLog(format!("Unknown tag {}", tag[0])))
        }
    }
}

/// WAL 핸들러: append 전용 writer와 replay 기능 제공
pub struct Wal {
    pub path: PathBuf,
    writer: BufWriter<File>,
}

impl Wal {
    /// 주어진 경로에 wal 파일을 생성 또는 append 모드로 엽니다
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, DbError> {
        let path = path.into();
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&path)?;
        let writer = BufWriter::new(file.try_clone()?);
        Ok(Wal { path, writer })
    }

    /// WAL에 레코드 append 후 flush
    pub fn append(&mut self, rec: &WalRecord) -> Result<(), DbError> {
        let bytes = rec.serialize();
        self.writer.write_all(&bytes)?;
        self.writer.flush()?;
        Ok(())
    }

    /// WAL을 처음부터 읽어 모든 레코드를 반환
    pub fn replay(&self) -> Result<Vec<WalRecord>, DbError> {
        let file = File::open(&self.path)?;
        let mut reader = BufReader::new(file);
        let mut records = Vec::new();
        loop {
            match WalRecord::deserialize_from(&mut reader)? {
                Some(r) => records.push(r),
                None => break,
            }
        }
        Ok(records)
    }
}
