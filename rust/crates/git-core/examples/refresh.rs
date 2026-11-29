use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("usage: refresh <root>"));
    let start = Instant::now();
    let repos = git_core::refresh_workspace(&root, git_core::default_concurrency(), &|| false);
    let errors = repos.iter().filter(|r| r.error.is_some()).count();
    println!("{} repos ({errors} errors) in {} ms", repos.len(), start.elapsed().as_millis());
}
