use std::{fs, path::Path};
use tempfile::TempDir;

/// A writable copy of the synthetic OpenForge checkout.
pub fn checkout() -> TempDir {
    let dir = TempDir::new().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/openforge/portfolio");
    fs::create_dir(dir.path().join("portfolio")).unwrap();
    for entry in fs::read_dir(fixtures).unwrap() {
        let entry = entry.unwrap();
        fs::copy(
            entry.path(),
            dir.path().join("portfolio").join(entry.file_name()),
        )
        .unwrap();
    }
    dir
}
