use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

// CPU를 혹사시키는 비효율적인 소수 판별 함수
fn is_prime(n: u64) -> bool {
    if n <= 1 {
        return false;
    }
    if n <= 3 {
        return true;
    }
    if n % 2 == 0 || n % 3 == 0 {
        return false;
    }

    let mut i = 5;
    while i * i <= n {
        if n % i == 0 || n % (i + 2) == 0 {
            return false;
        }
        i += 6;
    }

    true
}

fn single_threaded(target: u64) -> u64 {
    let start = Instant::now();

    let mut single_count = 0;
    for i in 1..target {
        if is_prime(i) {
            single_count += 1;
        }
    }

    println!("[1. Single Thread]");
    println!(" -> 찾은 소수 개수: {}", single_count);
    println!(" -> 소요 시간: {:?}\n", start.elapsed());

    single_count
}

fn multi_threaded_with_mutex(num_thread: u64, target: u64) -> u64 {
    let start = Instant::now();
    let mutex_count = Arc::new(Mutex::new(0));

    let mut handles = vec![];

    let chunk_size = target / num_thread;

    for t in 0..num_thread {
        let count_clone = Arc::clone(&mutex_count);
        let start_idx = t * chunk_size;
        let end_idx = if t == num_thread - 1 {
            target
        } else {
            (t + 1) * chunk_size
        };

        let handle = thread::spawn(move || {
            for i in start_idx..end_idx {
                if is_prime(i) {
                    // 소수를 찾을 때마다 무거운 자물쇠(mutetx)를 획득하고 풂
                    let mut num = count_clone.lock().unwrap();
                    *num += 1;
                }
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    println!("[2. Multi Thread + Shared Mutex]");
    println!(" -> 찾은 소수 개수: {}", *mutex_count.lock().unwrap());
    println!(" -> 소요 시간: {:?}\n", start.elapsed());

    *mutex_count.lock().unwrap()
}

fn multi_threaded_true(num_thread: u64, target: u64) -> u64 {
    let start = Instant::now();
    let mut handles = vec![];

    let chunk_size = target / num_thread;

    for t in 0..num_thread {
        let start_idx = t * chunk_size;
        let end_idx = if t == num_thread - 1 {
            target
        } else {
            (t + 1) * chunk_size
        };

        let handle = thread::spawn(move || {
            let mut local_count = 0; // 자물쇠 없는 독립적인 로컨 변수

            for i in start_idx..end_idx {
                if is_prime(i) {
                    local_count += 1;
                }
            }
            local_count
        });
        handles.push(handle);
    }

    let mut parallel_count = 0;
    for handle in handles {
        parallel_count += handle.join().unwrap();
    }

    println!("[3. Multi Thread + True Parallel (No Locks)]");
    println!(" -> 찾은 소수 개수: {}", parallel_count);
    println!(" -> 소요 시간: {:?}\n", start.elapsed());

    parallel_count
}

fn main() {
    const NUM_THREADS: u64 = 4;
    const TARGET_RANGE: u64 = 2_000_000;

    println!("=== Rust 멀티쓰레딩 벤치마크: 소수(Prime) 찾기 ===\n");
    println!(
        "검사 범위: 0 ~ {}, 쓰레드 수: {}\n",
        TARGET_RANGE, NUM_THREADS
    );

    // ==========================================
    // 테스트 1: 싱글 쓰레드 (Single Thread)
    // ==========================================
    let single_all = single_threaded(TARGET_RANGE);
    println!("");

    // ==========================================
    // 테스트 2: Mutex로 상태 공유 (Lock Contention 병목)
    // ==========================================
    // 소수를 찾을 때마다 하나의 공유 변수(Mutex)에 접근하여 숫자를 올립니다.
    let multi_mutex = multi_threaded_with_mutex(NUM_THREADS, TARGET_RANGE);
    println!("");

    // ==========================================
    // 테스트 3: 진정한 병렬 처리 (True Parallel - Map/Reduce)
    // ==========================================
    // 각 쓰레드가 자기만의 로컬 변수에 숫자를 세고, 마지막에 한 번만 합칩니다.
    let multi_parallel = multi_threaded_true(NUM_THREADS, TARGET_RANGE);
    println!("");
}
