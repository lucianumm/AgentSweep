mod common;
use common::*;
use engine::{Busy, Kind, Level, Presence};
use std::fs;

#[test]
fn a_conversation_is_one_item_with_its_project_and_task() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    fs::create_dir(shop.join(".git")).unwrap();
    fs::create_dir(shop.join("api")).unwrap();
    let main = h.claude(&shop.join("api"), ONE, "Fix the login by OAuth", 40);
    h.file(&format!(".claude/file-history/{ONE}/a@v1"), "old", 40);
    h.file(&format!(".claude/todos/{ONE}-agent-{ONE}.json"), "[]", 40);
    h.file(&format!(".claude/debug/{ONE}.txt"), "log", 40);
    let slug = main.parent().unwrap().to_path_buf();
    fs::create_dir_all(slug.join("memory")).unwrap();
    fs::write(slug.join("memory/MEMORY.md"), "keep").unwrap();
    let s = h.scan();
    let r = find(&s, "claude-code", Kind::Conversation);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].task.as_deref(), Some("Fix the login by OAuth"));
    // The repository, not the folder inside it.
    assert_eq!(r[0].project.as_ref(), Some(&shop));
    assert_eq!(r[0].presence, Some(Presence::Present));
    assert_eq!((r[0].parts.len(), r[0].level), (4, Level::History));
    assert!(!covers(&s, &slug.join("memory")));
    assert_eq!(s.projects[0].name.as_deref(), Some("shop"));
}
#[test]
fn leftovers_of_deleted_conversations_are_safe_and_grouped() {
    let h = Home::new();
    for i in 0..30 {
        h.file(
            &format!(
                ".claude/todos/{}-agent-x.json",
                GONE.replace("9999-9999", &format!("99{i:02}-9999"))
            ),
            "[]",
            9,
        );
    }
    h.file(&format!(".claude/file-history/{GONE}/f@v1"), "x", 9);
    let s = h.scan();
    let plan = find(&s, "claude-code", Kind::Plan);
    assert_eq!((plan.len(), plan[0].parts.len()), (1, 30));
    let c = find(&s, "claude-code", Kind::Checkpoint);
    assert!(
        s.residues
            .iter()
            .all(|r| r.orphan && r.level == Level::Safe && r.suggested())
    );
    assert_eq!(c.len(), 1);
}
#[test]
fn private_and_working_files_are_never_listed() {
    private_files(Home::new());
    // Windows keeps data and cache in one folder. Variables can do the same elsewhere.
    let mut h = Home::new();
    h.places.cache.clone_from(&h.places.data);
    h.places.state.clone_from(&h.places.data);
    private_files(h);
}
fn private_files(h: Home) {
    let keep = [
        ".claude/.credentials.json",
        ".claude/settings.json",
        ".claude/CLAUDE.md",
        ".claude/history.jsonl",
        ".claude/skills/a/SKILL.md",
        ".claude/plugins/installed_plugins.json",
        ".claude/agents/a.md",
        ".claude.json",
        ".codex/auth.json",
        ".codex/config.toml",
        ".codex/AGENTS.md",
        ".codex/history.jsonl",
        ".codex/state_5.sqlite",
        ".codex/memories/a.md",
        ".codex/skills/a/SKILL.md",
        ".gemini/oauth_creds.json",
        ".gemini/settings.json",
        ".gemini/GEMINI.md",
        ".gemini/tmp/shop/logs.json",
        ".qwen/oauth_creds.json",
        ".copilot/config.json",
        ".cursor/mcp.json",
        ".cursor/rules/a.md",
        ".codeium/windsurf/memories/a.md",
        ".continue/config.yaml",
        ".continue/index/globalContext.json",
        ".factory/auth.json",
        ".kimi/kimi.json",
        ".pi/agent/auth.json",
        "dev/shop/src/main.rs",
        "dev/shop/.env",
        "dev/shop/.aider.conf.yml",
        "dev/shop/.crush/crush.json",
    ];
    for k in keep {
        h.file(k, "keep", 300);
    }
    let data = |p: &str| h.places.data.join(p);
    for p in [
        "opencode/auth.json",
        "opencode/opencode.db",
        "goose/sessions/sessions.db",
    ] {
        fs::create_dir_all(data(p).parent().unwrap()).unwrap();
        fs::write(data(p), "keep").unwrap();
    }
    h.claude(&h.at("dev/shop"), ONE, "Hi", 40);
    let s = h.search(vec![h.places.home.clone()]);
    for k in keep {
        assert!(!covers(&s, &h.at(k)), "{k}");
    }
    for p in [
        "opencode/auth.json",
        "opencode/opencode.db",
        "goose/sessions/sessions.db",
    ] {
        assert!(!covers(&s, &data(p)), "{p}");
    }
}
#[test]
fn each_client_layout_gives_project_and_task() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    let cwd = serde_json::to_string(&shop).unwrap();
    h.file(
        &format!(".codex/sessions/2026/10/01/rollout-2026-10-01T10-00-00-{ONE}.jsonl"),
        &format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{ONE}\",\"cwd\":{cwd}}}}}\n{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"Codex ask\"}}}}\n"),
        50,
    );
    h.file(
        ".codex/session_index.jsonl",
        &format!("{{\"id\":\"{ONE}\",\"thread_name\":\"Codex name\",\"updated_at\":\"x\"}}\n"),
        50,
    );
    h.file(&format!(".codex/shell_snapshots/{ONE}.sh"), "x", 50);
    h.file(".codex/models_cache.json", "{}", 50);
    h.file(
        ".gemini/projects.json",
        &format!("{{\"projects\":{{{cwd}:\"shop\"}}}}"),
        50,
    );
    h.file(
        ".gemini/tmp/shop/chats/session-2026-10-01T10-00-abcd1234.jsonl",
        "{\"sessionId\":\"x\"}\n{\"type\":\"user\",\"content\":\"Gemini ask\"}\n",
        50,
    );
    h.file(".gemini/history/shop/HEAD", "x", 50);
    h.file(&format!(".qwen/projects/x/chats/{ONE}.jsonl"), &format!("{{\"type\":\"user\",\"cwd\":{cwd},\"message\":{{\"role\":\"user\",\"parts\":[{{\"text\":\"Qwen ask\"}}]}}}}\n"), 50);
    h.file(
        ".copilot/session-state/s1/workspace.yaml",
        &format!("id: s1\ncwd: {}\nsummary: Copilot ask\n", shop.display()),
        50,
    );
    let folder = format!(
        "file://{}{}",
        if cfg!(windows) { "/" } else { "" },
        shop.display().to_string().replace('\\', "/")
    );
    let user = |app: &str| h.places.config.join(app).join("User");
    let put = |p: std::path::PathBuf, s: &str| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, s).unwrap();
        age(&p, 50);
    };
    put(
        user("Code").join("workspaceStorage/w1/workspace.json"),
        &format!("{{\"folder\":\"{folder}\"}}"),
    );
    put(
        user("Code").join("workspaceStorage/w1/chatSessions/c1.json"),
        "{\"requests\":[{\"message\":{\"text\":\"Chat ask\"}}]}",
    );
    let roo = user("Code").join("globalStorage/rooveterinaryinc.roo-cline/tasks/t1");
    put(
        roo.join("history_item.json"),
        &format!("{{\"id\":\"t1\",\"task\":\"Roo ask\",\"workspace\":{cwd}}}"),
    );
    let cline = user("Cursor").join("globalStorage/saoudrizwan.claude-dev");
    put(
        cline.join("state/taskHistory.json"),
        &format!("[{{\"id\":\"7\",\"task\":\"Cline ask\",\"cwdOnTaskInitialization\":{cwd}}}]"),
    );
    put(cline.join("tasks/7/ui_messages.json"), "[]");
    put(
        cline.join("checkpoints/123/.git/config"),
        &format!("[core]\n\tworktree = {}\n", shop.display()),
    );
    let s = h.scan();
    for (agent, task) in [
        ("codex", "Codex name"),
        ("gemini", "Gemini ask"),
        ("qwen", "Qwen ask"),
        ("copilot", "Copilot ask"),
        ("copilot", "Chat ask"),
        ("roo", "Roo ask"),
        ("cline", "Cline ask"),
    ] {
        let r = find(&s, agent, Kind::Conversation);
        let r = r
            .iter()
            .find(|r| r.task.as_deref() == Some(task))
            .unwrap_or_else(|| panic!("{agent} {r:#?}"));
        assert_eq!(r.project.as_ref(), Some(&shop), "{agent}");
    }
    assert_eq!(find(&s, "codex", Kind::Conversation)[0].parts.len(), 2);
    assert_eq!(
        find(&s, "gemini", Kind::Checkpoint)[0].project.as_ref(),
        Some(&shop)
    );
    assert_eq!(
        find(&s, "cline", Kind::Checkpoint)[0].project.as_ref(),
        Some(&shop)
    );
}
#[test]
fn folder_names_lead_back_to_the_project() {
    let h = Home::new();
    let odd = h.dir("dev/my-shop.v2/web_app");
    let slug = engine::agents::dashes(&odd);
    assert_eq!(engine::agents::undash(&slug).as_ref(), Some(&odd));
    let log = h.places.cache.join("claude-cli-nodejs");
    let log = if cfg!(windows) {
        log.join("Cache")
    } else {
        log
    };
    fs::create_dir_all(log.join(&slug)).unwrap();
    fs::write(log.join(&slug).join("x.jsonl"), "x").unwrap();
    age(&log.join(&slug).join("x.jsonl"), 3);
    let s = h.scan();
    assert_eq!(
        find(&s, "claude-code", Kind::Log)[0].project.as_ref(),
        Some(&odd)
    );
}
#[test]
fn deleted_projects_are_told_apart_from_unavailable_ones() {
    let h = Home::new();
    h.dir("dev");
    h.claude(&h.at("dev/old"), ONE, "Old work", 200);
    let far = if cfg!(windows) {
        "Q:\\work\\far"
    } else {
        "/mnt/usb/far"
    };
    h.claude(far.as_ref(), TWO, "Far work", 200);
    let s = h.scan();
    let by = |t: &str| {
        s.residues
            .iter()
            .find(|r| r.task.as_deref() == Some(t))
            .unwrap()
            .presence
    };
    assert_eq!(by("Old work"), Some(Presence::Missing));
    assert_eq!(by("Far work"), Some(Presence::Unknown));
}
#[test]
fn work_in_progress_is_left_alone() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    let now = h.claude(&shop, ONE, "Writing now", 0);
    fs::write(&now, fs::read(&now).unwrap()).unwrap();
    h.claude(&shop, TWO, "Idle but open in a terminal", 9);
    h.file(
        ".claude/sessions/1.json",
        &format!("{{\"pid\":{},\"sessionId\":\"{TWO}\"}}", std::process::id()),
        0,
    );
    let s = h.scan();
    let by = |t: &str| {
        s.residues
            .iter()
            .find(|r| r.task.as_deref() == Some(t))
            .unwrap()
            .busy
    };
    assert_eq!(by("Writing now"), Some(Busy::Recent));
    assert_eq!(by("Idle but open in a terminal"), Some(Busy::Live));
}
#[cfg(target_os = "linux")]
#[test]
fn a_file_open_in_another_program_blocks_its_item() {
    let h = Home::new();
    let log = h.file(".codex/log/codex-tui.log", "x", 9);
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .stdin(fs::File::open(&log).unwrap())
        .spawn()
        .unwrap();
    let s = h.scan();
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(find(&s, "codex", Kind::Log)[0].busy, Some(Busy::Open));
}
#[test]
fn only_older_versions_are_offered() {
    let h = Home::new();
    for v in ["2.1.9", "2.1.10", "2.0.99"] {
        let p = h.places.data.join("claude/versions").join(v);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, v).unwrap();
        age(&p, 5);
    }
    let s = h.scan();
    let r = find(&s, "claude-code", Kind::OldVersion);
    let names: Vec<_> = r[0]
        .parts
        .iter()
        .map(|p| p.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["2.0.99", "2.1.9"]);
}
#[test]
fn a_wide_search_finds_other_profiles_and_project_files() {
    let h = Home::new();
    let line = "{\"type\":\"user\",\"cwd\":\"/x/y\",\"message\":{\"role\":\"user\",\"content\":\"Other profile\"}}\n";
    h.file(
        &format!("backup/old-pc/.claude/projects/-x-y/{ONE}.jsonl"),
        line,
        80,
    );
    h.file("dev/tool/.aider.tags.cache.v4/cache.db", "x", 80);
    h.file(
        "dev/tool/node_modules/pkg/.aider.tags.cache.v4/cache.db",
        "x",
        80,
    );
    assert!(h.scan().residues.is_empty());
    let s = h.search(vec![h.places.home.clone()]);
    assert_eq!(s.residues.len(), 2);
    assert_eq!(
        find(&s, "aider", Kind::Cache)[0].project,
        Some(h.at("dev/tool"))
    );
}
#[test]
fn titles_are_read_once() {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    let p = h.claude(&shop, ONE, "First", 9);
    let a = h.scan();
    let saved = h.places.own().join("titles.json");
    let text = fs::read_to_string(&saved)
        .unwrap()
        .replace("First", "Saved");
    fs::write(&saved, text).unwrap();
    assert_eq!(h.scan().residues[0].task.as_deref(), Some("Saved"));
    fs::write(
        &p,
        fs::read_to_string(&p).unwrap().replace("First", "Second"),
    )
    .unwrap();
    let b = h.scan();
    assert_eq!(b.residues[0].task.as_deref(), Some("Second"));
    assert_eq!(a.residues[0].id, b.residues[0].id);
}
#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    let h = Home::new();
    h.file("photos/a.jpg", "precious", 90);
    h.dir(".codex");
    std::os::unix::fs::symlink(h.at("photos"), h.at(".codex/tmp")).unwrap();
    h.file(".codex/cache/a", "x", 90);
    std::os::unix::fs::symlink(h.at("photos"), h.at(".codex/cache/link")).unwrap();
    let s = h.scan();
    assert_eq!((s.files, s.bytes), (1, 1));
}
#[test]
fn a_cache_folder_with_sign_ins_is_not_a_cache() {
    let h = Home::new();
    h.file(".codex/cache/auth.json", "secret", 90);
    h.file(".codex/log/a.log", "x", 90);
    let s = h.scan();
    assert!(find(&s, "codex", Kind::Cache).is_empty());
    assert_eq!(find(&s, "codex", Kind::Log).len(), 1);
}
