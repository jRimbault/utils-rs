//! Recursively finds Git repositories beneath a given path.
//! Mercurial and Jujutsu are supported through the `hg` and `jj` cargo features.
//! Designed for speed in interactive pipelines like: cd $(find_projects | fzf)
//!
//! Performance characteristics:
//! - Uses a simple single-threaded `walkdir` traversal
//! - Results are sorted for stable, predictable output across invocations
//! - Stops descending into repository roots to avoid redundant traversal
use clap::Parser;
use std::{
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};
use walkdir::{DirEntry, WalkDir};

/// Recursively list repositories beneath PATH (defaults to CWD)
#[derive(Parser)]
struct Args {
    /// Base directory to start the search
    #[arg(value_name = "PATH", default_value = ".")]
    path: PathBuf,
}

fn main() -> std::io::Result<()> {
    let args = Args::parse();
    let results = find_repos(&args.path);
    let mut stdout = BufWriter::new(std::io::stdout().lock());
    for r in results {
        writeln!(&mut stdout, "{}", r.display())?;
    }
    Ok(())
}

/// Sorted paths, relative to `base`, of the repositories beneath it.
/// Unreadable entries are skipped; repositories are not descended into.
fn find_repos(base: &Path) -> Vec<PathBuf> {
    let mut results = Vec::new();
    let mut walker = WalkDir::new(base).into_iter();
    while let Some(entry) = walker.next() {
        let Ok(entry) = entry else {
            continue;
        };
        if is_repo_root(&entry) {
            if let Ok(relative) = entry.path().strip_prefix(base) {
                results.push(relative.to_path_buf());
            }
            walker.skip_current_dir();
        }
    }
    results.sort();
    results
}

fn is_repo_root(dir: &DirEntry) -> bool {
    let path = dir.path();
    // Fast checks: ignore files; we only care about directories
    if !dir.file_type().is_dir() {
        return false;
    }
    // In linked worktrees and submodules `.git` is a file pointing at the real
    // git directory, so accept any kind of entry. Missing them would both hide
    // the checkout and make the walk descend through all of its contents.
    path.join(".git").exists()
        || (cfg!(feature = "hg") && path.join(".hg").is_dir())
        || (cfg!(feature = "jj") && path.join(".jj").is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_clones_and_worktrees_without_descending_into_them() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path();
        fs::create_dir_all(root.join("clone/.git")).unwrap();
        fs::create_dir_all(root.join("plain/src")).unwrap();
        // The nested repository must stay hidden: it proves the walk stops
        // at the worktree root.
        fs::create_dir_all(root.join("worktree/nested/.git")).unwrap();
        fs::write(
            root.join("worktree/.git"),
            "gitdir: ../clone/.git/worktrees/worktree\n",
        )
        .unwrap();

        assert_eq!(
            find_repos(root),
            [PathBuf::from("clone"), PathBuf::from("worktree")]
        );
    }

    #[test]
    fn detects_other_vcs_only_when_their_feature_is_enabled() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path();
        fs::create_dir_all(root.join("mercurial/.hg")).unwrap();
        fs::create_dir_all(root.join("jujutsu/.jj")).unwrap();

        let found = find_repos(root);

        assert_eq!(
            found.contains(&PathBuf::from("mercurial")),
            cfg!(feature = "hg")
        );
        assert_eq!(
            found.contains(&PathBuf::from("jujutsu")),
            cfg!(feature = "jj")
        );
    }
}
