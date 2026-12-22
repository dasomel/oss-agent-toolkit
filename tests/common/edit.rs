use serde_json::Value;
use std::{fs, path::Path};

/// Rewrite `portfolio/<file>` under `root` through `change`.
pub fn edit(root: &Path, file: &str, change: impl FnOnce(&mut Value)) {
    let path = root.join("portfolio").join(file);
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(&mut value);
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}
