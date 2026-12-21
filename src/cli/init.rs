//! `delve init [DIR] [--no-git]`: scaffold a new Delve library. The
//! scaffolding is the library's (`delve::init`), which `delve import` uses
//! too; this is the command.

use std::path::{Path, PathBuf};

use crate::cli::Options;
pub use delve::init::init_library;

pub fn run(options: &Options) -> Result<bool, String> {
    let target = match options.words.first() {
        Some(path) => PathBuf::from(path),
        None if options.dir_explicit => options.dir.clone(),
        None => PathBuf::from("."),
    };
    let outcome = init_library(&target, !options.no_git)?;
    println!("Initialized Delve library in {}", outcome.dir.display());
    println!("  README.md");
    println!("  FORMAT.md");
    println!("  pages/home.md");
    println!("  pages/getting-started.md");
    println!("  files/ (ignored by git in .gitignore)");
    if outcome.git_initialized {
        println!("  .git/ (git repository initialized)");
    }
    if target == Path::new(".") {
        println!("\nNext: run `delve` to open this library.");
    } else {
        println!("\nNext: run `delve --dir {}` to open this library.", target.display());
    }
    Ok(true)
}
