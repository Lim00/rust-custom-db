use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Read, Result as IoResult, Seek, SeekFrom, Write};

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
}
