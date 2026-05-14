use crate::errors::DbError;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, ErrorKind, Read, Result as IoResult, Seek, SeekFrom, Write};

pub struct SsTable {
    file_path: String,
    // 키를 주면 디스크 상의 바이트 오프셋(u64)을 알려주는 인메모리 목차
    index: BTreeMap<Vec<u8>, u64>,
}

impl SsTable {
    /// MemTable(BTreeMap)의 데이터를 디스크 파일로 저장하고 SsTable 객체를 반환
    pub fn flush_from_memtable(
        memtable_data: &BTreeMap<Vec<u8>, Vec<u8>>,
        path: &str,
    ) -> IoResult<Self> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);

        let mut index = BTreeMap::new();
        let mut current_offset: u64 = 0;

        println!("[SSTable] 플러시 시작: {}", path);

        for (key, value) in memtable_data {
            // 1. 현재 키의 위치를 목차에 기록
            index.insert(key.clone(), current_offset);

            let key_len = key.len() as u32;
            let val_len = value.len() as u32;

            // 2. 바이트 직렬화 (Big Endian)
            // 디스크에는 [키길이(4) | 키데이터 | 값길이(4) | 값데이터] 순으로 저장
            writer.write_all(&key_len.to_be_bytes())?;
            writer.write_all(key)?;
            writer.write_all(&val_len.to_be_bytes())?;
            writer.write_all(value)?;

            let written_bytes = 4 + key_len as u64 + 4 + val_len as u64;
            println!(
                "  -> 저장: {:?}, 오프셋: {} (크기: {} bytes)",
                String::from_utf8_lossy(key),
                current_offset,
                written_bytes
            );

            // 3. 다음 데이터를 위해 오프셋 전진
            current_offset += written_bytes;
        }

        writer.flush()?;
        println!("[SSTable] 플러시 완료. 총 크기: {} bytes\n", current_offset);

        Ok(SsTable {
            file_path: path.to_string(),
            index,
        })
    }

    /// 인메미로 목차를 통해 오프셋을 찾은 뒤, 디스크에서 데이터를 읽어옴
    pub fn get(&self, key: &[u8]) -> IoResult<Option<Vec<u8>>> {
        // 1. 목차(Index)에서 키를 검색
        if let Some(&offset) = self.index.get(key) {
            // 2. 오프셋을 찾았다면 디스크로 직접 점프
            let (_, value) = self.read_at_offset(offset)?;
            Ok(Some(value))
        } else {
            // 목차에 없으면 파일에 존재하지 않음
            Ok(None)
        }
    }

    /// 디스크의 특정 오프셋으로 순간이동(Seek)해서 데이터를 읽음
    fn read_at_offset(&self, offset: u64) -> IoResult<(Vec<u8>, Vec<u8>)> {
        let mut file = File::open(&self.file_path)?;

        // 핵심: 처음부터 읽지 않고 해당 오프셋으로 파일 헤더를 이동
        file.seek(SeekFrom::Start(offset))?;

        let mut len_buf = [0u8; 4];

        // Key 읽기
        file.read_exact(&mut len_buf)?;
        let key_len = u32::from_be_bytes(len_buf) as usize;
        let mut key_buf = vec![0u8; key_len];
        file.read_exact(&mut key_buf)?;

        // Value 읽기
        file.read_exact(&mut len_buf)?;
        let val_len = u32::from_be_bytes(len_buf) as usize;
        let mut val_buf = vec![0u8; val_len];
        file.read_exact(&mut val_buf)?;

        Ok((key_buf, val_buf))
    }

    /// 스캐너를 생성하여 파일 전체를 순차적으로 읽을 수 있도록 합니다.
    pub fn scanner(&self) -> IoResult<SsTableScanner> {
        let file = File::open(&self.file_path)?;
        // 버퍼링을 통해 디스크 I/O를 최적화 (요구사항: 최적화된 메모리 할당/버퍼 재사용 고려)
        let reader = BufReader::new(file);
        Ok(SsTableScanner { reader })
    }

    /// 두 개의 SSTable을 병합 정렬(Merge Sort) 방식으로 합치고 Tombstone을 제거합니다.
    pub fn compact(
        old_sst: &SsTable,
        new_sst: &SsTable,
        out_path: &str,
    ) -> Result<SsTable, DbError> {
        // 1. 각각의 스캐너를 생성하고 peekable 이터레이터로 래핑
        let mut old_iter = old_sst.scanner().map_err(DbError::Io)?.peekable();
        let mut new_iter = new_sst.scanner().map_err(DbError::Io)?.peekable();

        // 2. 새 파일에 기록하기 위한 Writer 및 목차 준비
        let file = File::create(out_path).map_err(DbError::Io)?;
        let mut writer = BufWriter::new(file);
        let mut index = BTreeMap::new();
        let mut current_offset: u64 = 0;

        // 공통 쓰기 매크로 (Tombstone 제거 포함)
        macro_rules! write_entry {
            ($k:expr, $v:expr) => {
                // Value가 비어있으면 Tombstone이므로 무시 (가비지 컬렉션)
                if !$v.is_empty() {
                    index.insert($k.clone(), current_offset);

                    let key_len = $k.len() as u32;
                    let val_len = $v.len() as u32;

                    writer
                        .write_all(&key_len.to_be_bytes())
                        .map_err(DbError::Io)?;
                    writer.write_all(&$k).map_err(DbError::Io)?;
                    writer
                        .write_all(&val_len.to_be_bytes())
                        .map_err(DbError::Io)?;
                    writer.write_all(&$v).map_err(DbError::Io)?;

                    current_offset += 4 + key_len as u64 + 4 + val_len as u64;
                }
            };
        }

        // 3. 투 포인터 방식으로 두 이터레이터를 순회하며 병합
        loop {
            match (old_iter.peek(), new_iter.peek()) {
                (Some((old_k, _)), Some((new_k, _))) => {
                    if old_k < new_k {
                        let (k, v) = old_iter.next().unwrap();
                        write_entry!(k, v);
                    } else if new_k < old_k {
                        let (k, v) = new_iter.next().unwrap();
                        write_entry!(k, v);
                    } else {
                        // 키가 같으면 최신 데이터(new_sst)가 승리
                        let _ = old_iter.next().unwrap(); // old는 버림
                        let (k, v) = new_iter.next().unwrap();
                        write_entry!(k, v);
                    }
                }
                (Some(_), None) => {
                    let (k, v) = old_iter.next().unwrap();
                    write_entry!(k, v);
                }
                (None, Some(_)) => {
                    let (k, v) = new_iter.next().unwrap();
                    write_entry!(k, v);
                }
                (None, None) => break,
            }
        }

        // 4. 버퍼 플러시 및 새로운 SsTable 반환
        writer.flush().map_err(DbError::Io)?;

        Ok(SsTable {
            file_path: out_path.to_string(),
            index,
        })
    }
}

/// SSTable의 데이터를 처음부터 끝까지 순차적으로 읽어내는 스캐너 구조체
pub struct SsTableScanner {
    reader: BufReader<File>,
}

impl Iterator for SsTableScanner {
    type Item = (Vec<u8>, Vec<u8>);

    fn next(&mut self) -> Option<Self::Item> {
        let mut len_buf = [0u8; 4];

        // 1. 4바이트를 읽어 Key 길이를 파악합니다.
        match self.reader.read_exact(&mut len_buf) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => {
                // 파일의 끝(EOF)에 도달하여 더 이상 읽을 데이터가 없으면 정상적인 종료로 None을 반환
                return None;
            }
            Err(e) => {
                // 그 외의 치명적인 I/O 에러 발생 시 panic으로 처리 (요구사항에 따라 주석 명시)
                panic!(
                    "SSTableScanner: 치명적인 I/O 에러로 Key 길이를 읽을 수 없습니다: {}",
                    e
                );
            }
        }
        let key_len = u32::from_be_bytes(len_buf) as usize;

        // 2. 길이만큼 바이트를 읽어 Key 배열을 만듭니다.
        let mut key_buf = vec![0u8; key_len];
        if let Err(e) = self.reader.read_exact(&mut key_buf) {
            panic!(
                "SSTableScanner: 치명적인 I/O 에러로 Key 데이터를 읽을 수 없습니다: {}",
                e
            );
        }

        // 3. 4바이트를 읽어 Value 길이를 파악합니다.
        if let Err(e) = self.reader.read_exact(&mut len_buf) {
            panic!(
                "SSTableScanner: 치명적인 I/O 에러로 Value 길이를 읽을 수 없습니다: {}",
                e
            );
        }
        let val_len = u32::from_be_bytes(len_buf) as usize;

        // 4. 길이만큼 바이트를 읽어 Value 배열을 만듭니다.
        let mut val_buf = vec![0u8; val_len];
        if let Err(e) = self.reader.read_exact(&mut val_buf) {
            panic!(
                "SSTableScanner: 치명적인 I/O 에러로 Value 데이터를 읽을 수 없습니다: {}",
                e
            );
        }

        // 5. 데이터를 성공적으로 읽으면 Some((key, value))를 반환합니다.
        Some((key_buf, val_buf))
    }
}
