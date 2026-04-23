use std::collections::BTreeMap;
use std::fs;

// custom_db 라이브러리에서 sstable 모듈을 가져옵니다.
use custom_db::sstable::SsTable;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. 가상의 MemTable에 데이터 적재 (알파벳 순으로 BTreeMap에 자동 정렬됨)
    let mut memtable_data: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();

    memtable_data.insert(b"apple".to_vec(), b"red".to_vec());
    memtable_data.insert(b"banana".to_vec(), b"yellow".to_vec());
    memtable_data.insert(b"cherry".to_vec(), b"dark_red".to_vec());
    memtable_data.insert(b"date".to_vec(), b"brown".to_vec());
    memtable_data.insert(b"1".to_vec(), b"45873948579".to_vec());
    memtable_data.insert(b"2".to_vec(), b"55777738".to_vec());
    memtable_data.insert(b"3".to_vec(), b"4548nfnfnnf".to_vec());

    // 테스트용 파일명
    let sstable_path = "test_data_01.sst";

    // 2. MemTable을 디스크의 SSTable로 플러시!
    let sstable = SsTable::flush_from_memtable(&memtable_data, sstable_path)?;

    // 3. 테스트: 디스크(SSTable)에서 특정 키를 Seek하여 조회해보기
    println!("[테스트] 디스크에서 'cherry' 데이터 찾기...");
    match sstable.get(b"cherry")? {
        Some(val) => println!("-> 찾았습니다! Value: {}", String::from_utf8_lossy(&val)),
        None => println!("-> 데이터가 없습니다."),
    }

    println!("[테스트] 디스크에서 'grape' (없는 데이터) 찾기...");
    match sstable.get(b"grape")? {
        Some(val) => println!("-> 찾았습니다! Value: {}", String::from_utf8_lossy(&val)),
        None => println!("-> 데이터가 없습니다. (정상 동작)"),
    }

    // (선택) 테스트가 끝난 후 만들어진 디스크 파일 삭제
    // fs::remove_file(sstable_path)?;

    Ok(())
}
