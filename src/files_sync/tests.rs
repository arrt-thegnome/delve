use super::*;
use crate::testdir::TestDir;

#[test]
fn the_files_folder_sits_beside_an_ssh_remotes_bare_repo() {
    assert_eq!(remote_target("nas:git/library.git").as_deref(), Some("nas:git/library.files/"));
    assert_eq!(remote_target("host:git/x.git").as_deref(), Some("host:git/x.files/"));
    assert_eq!(remote_target("me@host:git/x").as_deref(), Some("me@host:git/x.files/"));
    assert_eq!(remote_target("ssh://host/srv/x.git").as_deref(), Some("ssh://host/srv/x.files/"));
    assert_eq!(remote_target("ssh://me@host:2222/srv/x.git/").as_deref(), Some("ssh://me@host:2222/srv/x.files/"));
    for none in ["https://example.org/x.git", "http://h/x.git", "git://h/x.git", "file:///srv/x.git", "/srv/x.git", "../x.git", "./x", "~/x.git", "C:\\x.git", ""] {
        assert_eq!(remote_target(none), None, "{none}");
    }
}

#[test]
fn the_rsync_line_mirrors_both_ways_and_never_deletes() {
    let local = Path::new("/lib/files");
    let pull = rsync_args("nas:git/library.files/", local, Way::Pull, &[]);
    let push = rsync_args("nas:git/library.files/", local, Way::Push, &[]);
    for args in [&pull, &push] {
        assert!(!args.iter().any(|a| a.contains("delete")), "{args:?}");
        assert!(args.contains(&"-a".to_string()) && args.contains(&"--update".to_string()), "{args:?}");
        assert!(args.iter().any(|a| a.starts_with("ssh ") && a.contains("BatchMode=yes")), "{args:?}");
        assert!(args.contains(&"--rsync-path=mkdir -p 'git/library.files' && rsync".to_string()), "{args:?}");
    }
    assert_eq!(pull[pull.len() - 2..], ["nas:git/library.files/".to_string(), "/lib/files/".to_string()]);
    assert_eq!(push[push.len() - 2..], ["/lib/files/".to_string(), "nas:git/library.files/".to_string()]);
    // ssh:// becomes rsync's host:/path, its port goes to ssh.
    let url = rsync_args("ssh://me@host:2222/srv/x.files/", local, Way::Push, &[]);
    assert_eq!(url.last().unwrap(), "me@host:/srv/x.files/");
    assert!(url.iter().any(|a| a.starts_with("ssh ") && a.ends_with(" -p 2222")), "{url:?}");
    let home = rsync_args("ssh://host/~/x.files/", local, Way::Pull, &[]);
    assert!(home.contains(&"--rsync-path=mkdir -p ~/'x.files' && rsync".to_string()), "{home:?}");
}

#[test]
fn both_ways_leave_out_the_trash_list_and_the_remotes_trash() {
    let local = Path::new("/lib/files");
    let gone = vec!["old.pdf".to_string(), "a [draft]*.png".to_string()];
    for way in [Way::Pull, Way::Push] {
        let args = rsync_args("nas:git/library.files/", local, way, &gone);
        for exclude in ["--exclude=/old.pdf", "--exclude=/a \\[draft]\\*.png", "--exclude=/.trash/"] {
            assert!(args.contains(&exclude.to_string()), "{way:?} {exclude}: {args:?}");
        }
        assert!(!args.iter().any(|a| a.contains("delete")), "{args:?}");
        // The excludes come before the folders, which stay last.
        assert_eq!(args.len() - 2, args.iter().rposition(|a| a.starts_with("--rsync-path")).unwrap() + 1, "{args:?}");
    }
}

#[test]
fn the_remote_moves_listed_names_into_its_trash_in_one_ssh_call() {
    assert_eq!(remote_trash_args("nas:git/library.files/", &[]), None, "nothing listed, no ssh");
    let gone = vec!["old.pdf".to_string(), "it's here.pdf".to_string()];
    let args = remote_trash_args("ssh://me@nas:2222/srv/library.files/", &gone).unwrap();
    assert!(args.contains(&"BatchMode=yes".to_string()), "{args:?}");
    assert_eq!(args[args.len() - 4..args.len() - 2], ["-p".to_string(), "2222".to_string()]);
    assert_eq!(args[args.len() - 2], "me@nas");
    let script = args.last().unwrap();
    assert!(script.starts_with("cd '/srv/library.files' 2>/dev/null || exit 0; mkdir -p .trash && "), "{script}");
    assert!(script.contains("for n in 'old.pdf' 'it'\\''s here.pdf'; do"), "each name quoted for the remote shell: {script}");
    assert!(script.contains("if [ -e \"$n\" ]") && script.contains("mv -f -- \"$n\" \"$t\""), "only a name still there moves: {script}");
    // Parent's review of 10.2a-2: a byte-identical copy already in .trash/
    // drops the newcomer (nothing lost); any other copy keeps both.
    assert!(script.contains("if [ -e \"$t\" ]; then if cmp -s -- \"$n\" \"$t\"; then rm -f -- \"$n\"; continue; fi;"), "{script}");
    assert_eq!(script.matches("rm ").count(), 1, "removes only a copy already in the trash: {script}");
    let home = remote_trash_args("nas:git/library.files/", &gone).unwrap();
    assert!(home.last().unwrap().starts_with("cd 'git/library.files' "), "{home:?}");
}

#[test]
fn a_listed_name_still_here_goes_to_the_trash() {
    let dir = TestDir::new("files-sync-gone-here");
    std::fs::create_dir_all(dir.join("files")).unwrap();
    for name in ["old.pdf", "keep.pdf"] {
        std::fs::write(dir.join("files").join(name), name).unwrap();
    }
    std::fs::write(dir.join("README.md"), "x").unwrap();
    std::fs::write(dir.join(crate::files::GONE), "../README.md\t2026-12-01\nnot-here.pdf\t2026-12-01\nold.pdf\t2026-12-01\n").unwrap();
    let sent = std::cell::RefCell::new(Vec::new());
    let fake = |p: &Path| {
        sent.borrow_mut().push(p.to_path_buf());
        Ok(())
    };
    assert_eq!(trash_gone_here(&dir, &fake), Ok((vec!["old.pdf".to_string()], Vec::new())));
    assert_eq!(*sent.borrow(), [dir.join("files/old.pdf")], "a name reaching outside files/ is never touched");
    let failing = |_: &Path| Err("no trash here".to_string());
    assert!(trash_gone_here(&dir, &failing).unwrap_err().contains("no trash here"));
}

/// Parent's review of 10.2a-2: a listed name a page here still uses (the
/// page came from another machine while this one trashed the file) stays,
/// and isn't left out of rsync or taken from the remote.
#[test]
fn a_listed_name_a_page_uses_here_is_kept() {
    let dir = TestDir::new("files-sync-gone-used");
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    for name in ["old.pdf", "used.pdf"] {
        std::fs::write(dir.join("files").join(name), name).unwrap();
    }
    std::fs::write(dir.join("README.md"), "# Library\n\n- [[p]]\n").unwrap();
    std::fs::write(dir.join("pages/p.md"), "---\ntitle: P\n---\nThe figure: ![[used.pdf]]\n").unwrap();
    std::fs::write(dir.join(crate::files::GONE), "old.pdf\t2026-12-01\nused.pdf\t2026-12-01\n").unwrap();
    assert_eq!(gone_unused(&dir), (vec!["old.pdf".to_string()], vec!["used.pdf".to_string()]));
    let sent = std::cell::RefCell::new(Vec::new());
    let fake = |p: &Path| {
        sent.borrow_mut().push(p.to_path_buf());
        Ok(())
    };
    assert_eq!(trash_gone_here(&dir, &fake), Ok((vec!["old.pdf".to_string()], vec!["used.pdf".to_string()])));
    assert_eq!(*sent.borrow(), [dir.join("files/old.pdf")], "used.pdf is never trashed");
}

#[test]
fn a_library_keeps_files_when_its_folder_or_its_ignore_line_is_there() {
    let dir = TestDir::new("files-sync-in-use");
    assert!(!in_use(&dir));
    std::fs::write(dir.join(".gitignore"), "target/\n/files/\n").unwrap();
    assert!(in_use(&dir), "a fresh clone with the ignore line");
    let other = TestDir::new("files-sync-in-use-folder");
    std::fs::create_dir_all(other.join("files")).unwrap();
    assert!(in_use(&other));
    // Outside a git repo, with files: no remote, so files don't sync.
    assert_eq!(mirror(&other, Way::Push), Ok(Some(NOT_THIS_REMOTE.to_string())));
    // No files kept: nothing to say.
    let none = TestDir::new("files-sync-none");
    assert_eq!(mirror(&none, Way::Pull), Ok(None));
}
