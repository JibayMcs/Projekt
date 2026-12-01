//! Keeps the embedded catalog (`include_str!` of `locales/`) in step with the checkout.
//!
//! Cargo judges freshness by file dates. Parallel worktrees (IDEuh tasks) share one target
//! directory, so an artifact built from another worktree can look newer than this worktree's
//! files and be reused with another catalog. The build script depends on `IDEUH_WORKTREE`, so
//! switching worktree forces a rebuild.

fn main() {
    println!("cargo:rerun-if-changed=locales");
    println!("cargo:rerun-if-env-changed=IDEUH_WORKTREE");
}
