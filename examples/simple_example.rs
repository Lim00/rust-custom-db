use custom_db::SimpleDb;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 테스트용 디렉터리 초기화
    let _ = fs::remove_dir_all("exampledb");
    let mut db = SimpleDb::open("exampledb", 1024)?;
    db.put(b"hello".to_vec(), b"world".to_vec())?;
    let v = db.get(b"hello")?;
    println!("got: {}", String::from_utf8_lossy(&v));
    db.put(b"This".to_vec(), b"is".to_vec())?;
    db.put(b"example".to_vec(), b"of".to_vec())?;
    db.put(b"custom_db".to_vec(), b"Rust".to_vec())?;
    // db.delete(b"hello".to_vec())?;
    match db.get(b"hello") {
        Ok(_) => println!("unexpected"),
        Err(e) => println!("after delete: {:?}", e),
    }

    let v2 = db.get(b"example")?;
    println!("got: {}", String::from_utf8_lossy(&v2));

    Ok(())
}
