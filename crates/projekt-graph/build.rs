//! Node file discovery: each `src/nodes/*.rs` file becomes a module, with no list to keep
//! up to date (adding a node = adding a file). The generated module is included by
//! `src/lib.rs`; registration itself goes through `inventory`.

use std::path::Path;

fn main() {
    let dir = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/nodes");
    println!("cargo:rerun-if-changed={}", dir.display());
    // The generated file holds absolute paths of this checkout: rebuild when the worktree changes
    // (parallel worktrees share one target directory).
    println!("cargo:rerun-if-env-changed=IDEUH_WORKTREE");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default();
    files.retain(|p| p.extension().is_some_and(|x| x == "rs"));
    files.sort();
    let mut code = String::new();
    for f in &files {
        let name = f.file_stem().unwrap().to_string_lossy();
        assert!(
            name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit()),
            "invalid node file name (letters, digits and _ only): {}",
            f.display()
        );
        code.push_str(&format!("#[path = {:?}]\nmod {name};\n", f.display().to_string()));
    }
    let output = Path::new(&std::env::var("OUT_DIR").unwrap()).join("nodes.rs");
    std::fs::write(output, code).unwrap();
}
