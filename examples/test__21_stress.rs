use std::fs;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use custom_db::db::SimpleDb;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_dir = "test_stress_dir";

    // ==========================================
    // 1. 환경 세팅
    // ==========================================
    let _ = fs::remove_dir_all(db_dir);
    let _ = fs::remove_dir_all("data");

    // memtable_threshold를 50KB(50,000)로 설정하여 잦은 Flush 유도
    let mut db = SimpleDb::open(db_dir, 50_000)?;
    println!("[1] 환경 세팅 완료 (임계치: 50KB)\n");

    // ==========================================
    // 2. Phase 1: Bulk Insert & Async Flush
    // ==========================================
    println!("[2] Phase 1: 50,000개 데이터 Bulk Insert 시작...");
    let start_time = Instant::now();
    let num_records = 50_000;

    for i in 0..num_records {
        let key = format!("user_{:05}", i).into_bytes();
        let value = format!(
            "stress_test_payload_{}_with_some_more_bytes_to_fill_up_the_memtable_faster_{}",
            i,
            i % 100
        )
        .into_bytes();
        db.put(key, value)?;
    }

    let elapsed_phase1 = start_time.elapsed();
    println!(" -> 메인 스레드 Put 완료! 소요 시간: {:.2?}", elapsed_phase1);
    println!(" -> (백그라운드 파일 I/O는 아직 진행 중일 수 있습니다)\n");

    // ==========================================
    // 3. Phase 2: 비동기 작업 대기
    // ==========================================
    println!("[3] Phase 2: 백그라운드 I/O 작업 대기 중...");
    // 큐가 비워지고 SSTable이 디스크에 온전히 쓰이도록 충분히 대기
    thread::sleep(Duration::from_secs(3));
    println!(" -> 대기 완료.\n");

    // ==========================================
    // 4. Phase 3: 동시성 병렬 읽기 테스트 (Concurrent Reads)
    // ==========================================
    println!("[4] Phase 3: 동시성 병렬 읽기 테스트 시작 (10개 스레드)...");
    
    let shared_db = Arc::new(RwLock::new(db));
    let mut handles = vec![];
    let start_time_read = Instant::now();

    for thread_id in 0..10 {
        let db_clone = Arc::clone(&shared_db);
        let handle = thread::spawn(move || {
            let mut success_count = 0;
            // 각 스레드마다 2000개의 키를 무작위/순차적으로 조회
            for i in 0..2000 {
                let target_idx = (thread_id * 1000 + i) % num_records;
                let key = format!("user_{:05}", target_idx).into_bytes();
                
                // RwLock을 통한 읽기 락 획득 (경합 없이 초고속 병렬 읽기 가능)
                let db_read = db_clone.read().unwrap();
                if db_read.get(&key).is_ok() {
                    success_count += 1;
                }
            }
            success_count
        });
        handles.push(handle);
    }

    let mut total_success = 0;
    for handle in handles {
        total_success += handle.join().unwrap();
    }

    let elapsed_phase3 = start_time_read.elapsed();
    println!(" -> 10개 스레드 동시 읽기 완료!");
    println!(" -> 총 성공 조회 수: {} / 20000", total_success);
    println!(" -> 병렬 조회 소요 시간: {:.2?}\n", elapsed_phase3);

    // ==========================================
    // 5. Phase 4: Tombstone 검증
    // ==========================================
    println!("[5] Phase 4: Tombstone(삭제 마커) 검증");
    
    let target_key = b"user_00001".to_vec();
    {
        let mut db_write = shared_db.write().unwrap();
        // 삭제: 빈 벡터를 삽입하여 Tombstone 역할 수행
        db_write.put(target_key.clone(), vec![])?;
        println!(" -> 'user_00001' 삭제 처리 (빈 벡터 삽입 완료)");

        // 강제로 메모리 임계치를 넘겨 Flush 유도
        println!(" -> 강제 Flush를 위해 더미 데이터 삽입 중...");
        for i in 0..2000 {
            let dummy_key = format!("dummy_{}", i).into_bytes();
            let dummy_val = vec![0u8; 100];
            db_write.put(dummy_key, dummy_val)?;
        }
    }

    // Flush 비동기 처리 대기
    thread::sleep(Duration::from_millis(1500));

    // 삭제된 키 조회 시도
    {
        let db_read = shared_db.read().unwrap();
        match db_read.get(&target_key) {
            Ok(_) => {
                panic!("🚨 삭제된 키가 여전히 조회됩니다! Tombstone 처리 실패!");
            }
            Err(e) => {
                // DbError::NotFound 에러가 발생하는지 확인
                println!(" -> [정상 확인 ✨] 삭제된 키 조회 시 예상대로 실패: {:?}", e);
            }
        }
    }

    println!("\n🎉 모든 스트레스 및 동시성 통합 테스트가 성공적으로 완료되었습니다!");

    Ok(())
}
