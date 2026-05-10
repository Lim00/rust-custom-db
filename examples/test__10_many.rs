use std::fs;
use std::time::Instant;

use custom_db::db::SimpleDb;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_dir = "test_data_dir";

    // 1. 깨끗한 테스트를 위해 기존 폴더 밀기
    let _ = fs::remove_dir_all(db_dir);
    let _ = fs::remove_dir_all("data");

    // 2. DB 열기: 임계치를 50,000 바이트로 낮게 설정해서 강제 Flush 유도
    let mut db = SimpleDb::open(db_dir, 50_000)?;
    println!("[1] 데이터베이스 초기화 완료 (임계치: 50KB)\n");

    // ==========================================
    // 테스트 1: 대용량 데이터 벌크 인서트 (Bulk Insert)
    // ==========================================
    println!("[2] 10,000개 데이터 인서트 시작...");
    let start_time = Instant::now();

    for i in 0..10_000 {
        // Key: user_0000 ~ user_9999
        let key = format!("user_{:04}", i).into_bytes();
        // Value: data_payload_0000... (약간의 더미 텍스트 추가)
        let value = format!(
            "data_payload_for_user_{}_with_some_extra_bytes_{}",
            i,
            i % 60
        )
        .into_bytes();

        db.put(key, value)?;
    }

    let elapsed = start_time.elapsed();
    println!(
        " -> 완료! 소요 시간: {:.2?}. (디스크에 sst 파일들이 생성되었는지 확인해보세요!)\n",
        elapsed
    );

    // ==========================================
    // 테스트 2: 데이터 조회 (Get)
    // ==========================================
    println!("[3] 데이터 조회 테스트");

    // 디스크 어딘가(SSTable)에 묻혀있을 데이터
    let test_key_1 = b"user_2500".to_vec();
    // 방금 들어간 메모리(MemTable)에 있을 확률이 높은 데이터
    let test_key_2 = b"user_9998".to_vec();

    match db.get(&test_key_1) {
        Ok(val) => println!(
            " -> [성공] user_2500 찾음: {}",
            String::from_utf8_lossy(&val)
        ),
        Err(_) => println!(" -> [실패] user_2500 못 찾음!"),
    }

    match db.get(&test_key_2) {
        Ok(val) => println!(
            " -> [성공] user_9999 찾음: {}\n",
            String::from_utf8_lossy(&val)
        ),
        Err(_) => println!(" -> [실패] user_9999 못 찾음!\n"),
    }

    // // ==========================================
    // // 테스트 3: 데이터 삭제 및 부활 방지 (Delete & Tombstone)
    // // ==========================================
    // println!("[4] 데이터 삭제 테스트 (user_2500)");
    // db.delete(test_key_1.clone())?;
    // println!(" -> 삭제(Tombstone 발행) 완료.");

    println!(" -> 삭제된 데이터 다시 조회 시도...");
    match db.get(&test_key_1) {
        Ok(val) => {
            // 이 메시지가 뜨면 Tombstone 로직이 실패한 것입니다!
            println!(
                " -> [버그 발생 🚨] 지웠는데 데이터가 부활했습니다! : {}",
                String::from_utf8_lossy(&val)
            );
        }
        Err(e) => {
            // 정상적으로 NotFound가 떠야 합니다.
            println!(
                " -> [정상 확인 ✨] 데이터를 찾을 수 없습니다. (에러: {:?})\n",
                e
            );
        }
    }

    println!("🎉 모든 대용량 통합 테스트가 성공적으로 완료되었습니다!");
    Ok(())
}
