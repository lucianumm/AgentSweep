mod common;
use common::*;
use engine::{Kind, Vault, clean, fault, quarantine::State};
use std::{fs, path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-C",
        ])
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}
#[test]
fn everything_comes_back_as_it_was() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    let a = h.claude(&shop, ONE, "Task", 40);
    let b = h.file(&format!(".claude/file-history/{ONE}/deep/x@v1"), "copy", 40);
    let s = h.scan();
    let done = clean(&h.places, &s.residues, "person").unwrap();
    assert!(done.iter().all(|o| o.error.is_none()), "{done:?}");
    assert!(!exists(&a) && !exists(&b));
    assert!(h.scan().residues.is_empty());
    let held = Vault::list(&h.places);
    assert_eq!((held.len(), held[0].state), (1, State::Held));
    Vault::open(&h.places)
        .unwrap()
        .restore(&held[0].id)
        .unwrap();
    assert_eq!(fs::read_to_string(&b).unwrap(), "copy");
    assert_eq!(
        h.scan().residues[0].fingerprint(),
        s.residues[0].fingerprint()
    );
    assert!(Vault::list(&h.places).is_empty());
}
#[test]
fn only_purge_deletes() {
    let h = Home::new();
    h.file(".codex/cache/a", "x", 9);
    let s = h.scan();
    clean(&h.places, &s.residues, "agent").unwrap();
    let held = Vault::list(&h.places);
    assert_eq!(held[0].by, "agent");
    let vault = Vault::open(&h.places).unwrap();
    vault.purge(&held[0].id).unwrap();
    assert!(Vault::list(&h.places).is_empty());
    assert_eq!(
        fs::read_dir(h.places.own().join("quarantine"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(fault(&vault.restore(&held[0].id).unwrap_err()), "missing");
}
#[test]
fn a_change_after_the_scan_stops_the_move() {
    let h = Home::new();
    let f = h.file(".codex/cache/a", "x", 9);
    h.file(".gemini/tmp/bin/rg", "x", 9);
    let s = h.scan();
    fs::write(&f, "longer").unwrap();
    age(&f, 1);
    let done = clean(&h.places, &s.residues, "person").unwrap();
    let errors: Vec<_> = done.iter().filter_map(|o| o.error.as_deref()).collect();
    assert_eq!((done.len(), errors), (2, vec!["changed"]));
    assert!(exists(&f));
}
#[test]
fn restore_never_replaces() {
    let h = Home::new();
    let f = h.file(".codex/models_cache.json", "old", 9);
    clean(&h.places, &h.scan().residues, "person").unwrap();
    fs::write(&f, "new").unwrap();
    let id = Vault::list(&h.places)[0].id.clone();
    let vault = Vault::open(&h.places).unwrap();
    assert_eq!(fault(&vault.restore(&id).unwrap_err()), "collision");
    assert_eq!(fs::read_to_string(&f).unwrap(), "new");
    fs::remove_file(&f).unwrap();
    vault.restore(&id).unwrap();
    assert_eq!(fs::read_to_string(&f).unwrap(), "old");
}
#[test]
fn interrupted_moves_are_undone_and_interrupted_restores_finish() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    let a = h.claude(&shop, ONE, "Task", 40);
    let b = h.file(&format!(".claude/debug/{ONE}.txt"), "log", 40);
    let set = |state: &str| {
        let dir = h
            .places
            .own()
            .join("quarantine")
            .join(&Vault::list(&h.places)[0].id);
        let f = dir.join("record.json");
        let s = fs::read_to_string(&f).unwrap();
        fs::write(&f, s.replacen("\"held\"", &format!("\"{state}\""), 1)).unwrap();
        dir
    };
    clean(&h.places, &h.scan().residues, "person").unwrap();
    // One of the two parts had not left yet.
    let dir = set("moving");
    let first = Vault::list(&h.places)[0]
        .residue
        .parts
        .iter()
        .position(|p| p.path == b)
        .unwrap();
    fs::rename(dir.join(first.to_string()), &b).unwrap();
    drop(Vault::open(&h.places).unwrap());
    assert!(exists(&a) && exists(&b) && Vault::list(&h.places).is_empty());
    clean(&h.places, &h.scan().residues, "person").unwrap();
    set("restoring");
    drop(Vault::open(&h.places).unwrap());
    assert!(exists(&a) && exists(&b) && Vault::list(&h.places).is_empty());
}
#[test]
fn one_user_of_the_vault_at_a_time() {
    let h = Home::new();
    let _one = Vault::open(&h.places).unwrap();
    assert_eq!(fault(&Vault::open(&h.places).err().unwrap()), "busy");
}
#[test]
fn a_closed_vault_is_free_even_while_programs_start() {
    let h = Home::new();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = std::process::Command::new("git").arg("--version").output();
                }
            });
        }
        let busy = (0..300).filter(|_| Vault::open(&h.places).is_err()).count();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(busy, 0);
    });
}
#[test]
fn a_worktree_with_unsaved_code_stays() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    git(&shop, &["init", "-q", "-b", "main"]);
    fs::write(shop.join("a.txt"), "a").unwrap();
    git(&shop, &["add", "."]);
    git(&shop, &["commit", "-qm", "a"]);
    git(
        &shop,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "fix-login",
            ".claude/worktrees/w1",
        ],
    );
    h.claude(
        &shop.join(".claude").join("worktrees").join("w1"),
        ONE,
        "In a worktree",
        40,
    );
    let tree = shop.join(".claude").join("worktrees").join("w1");
    for f in ["a.txt", ".git"] {
        age(&tree.join(f), 40);
    }
    let one = || {
        let s = h.scan();
        let r = find(&s, "claude-code", Kind::Worktree)[0].clone();
        assert_eq!(r.task.as_deref(), Some("fix-login"));
        assert_eq!(r.project.as_ref(), Some(&shop));
        assert_eq!(
            find(&s, "claude-code", Kind::Conversation)[0]
                .project
                .as_ref(),
            Some(&shop)
        );
        clean(&h.places, &[r], "person").unwrap()[0].error.clone()
    };
    fs::write(tree.join("new.txt"), "unsaved").unwrap();
    age(&tree.join("new.txt"), 40);
    assert_eq!(one().as_deref(), Some("uncommitted"));
    fs::remove_file(tree.join("new.txt")).unwrap();
    // A commit that no branch holds.
    git(&tree, &["checkout", "-q", "--detach"]);
    git(&tree, &["commit", "-q", "--allow-empty", "-m", "loose"]);
    let s = h.scan();
    let r = find(&s, "claude-code", Kind::Worktree)[0].clone();
    assert_eq!(
        clean(&h.places, &[r], "person").unwrap()[0]
            .error
            .as_deref(),
        Some("uncommitted")
    );
    git(&tree, &["checkout", "-q", "fix-login"]);
    assert_eq!(one(), None);
    assert!(!exists(&tree));
}
#[cfg(target_os = "linux")]
#[test]
fn moves_across_drives_are_copied_and_compared() {
    use std::os::unix::fs::MetadataExt;
    let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    let h = Home::new();
    if other.path().metadata().unwrap().dev() == h.dir.path().metadata().unwrap().dev() {
        return;
    }
    let mut places = h.places.clone();
    places.data = other.path().join("data");
    let f = h.file(".codex/cache/deep/a", "content", 9);
    std::os::unix::fs::symlink("deep", h.at(".codex/cache/link")).unwrap();
    let scan = || {
        engine::scan::run(
            &places,
            &Default::default(),
            &Default::default(),
            &Default::default(),
        )
        .unwrap()
    };
    let before = scan().residues;
    assert_eq!(clean(&places, &before, "person").unwrap()[0].error, None);
    assert!(!exists(&f));
    assert_eq!(fs::read_dir(h.at(".codex")).unwrap().count(), 0);
    let id = Vault::list(&places)[0].id.clone();
    Vault::open(&places).unwrap().restore(&id).unwrap();
    assert_eq!(
        fs::read_link(h.at(".codex/cache/link")).unwrap(),
        Path::new("deep")
    );
    assert_eq!(scan().residues[0].fingerprint(), before[0].fingerprint());
}
