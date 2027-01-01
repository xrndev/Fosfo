//! Exports a test database to a backup file. Usage: copia <base.db> <copia.json>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let store = lumbra_core::store::Store::open(std::path::Path::new(&a[1])).unwrap();
    std::fs::write(&a[2], store.export().unwrap().to_string()).unwrap();
}
