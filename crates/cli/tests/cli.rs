#[path = "../../engine/tests/common/mod.rs"]
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn cmd(h: &Home, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_agentsweep"));
    c.args(args)
        .env("AGENTSWEEP_HOME", &h.places.home)
        .env_remove("AGENTSWEEP_DATA")
        .stdin(Stdio::null());
    c
}
fn run(h: &Home, args: &[&str]) -> Output {
    cmd(h, args).output().unwrap()
}
fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn data(o: &Output) -> Value {
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"))
}
fn sample() -> Home {
    let h = Home::new();
    let shop = h.dir("dev/shop");
    h.claude(&shop, ONE, "Fix the login", 100);
    h.claude(&h.at("dev/old"), TWO, "Old work", 200);
    h.file(".codex/cache/a", "cached", 9);
    h
}
#[test]
fn the_report_names_projects_tasks_and_places() {
    let h = sample();
    let o = text(&run(&h, &["--lang", "en"]));
    for s in [
        "shop",
        "Conversation: Fix the login",
        "The project folder no longer exists",
        "Codex",
        "agentsweep clean --safe",
    ] {
        assert!(o.contains(s), "{s}\n{o}");
    }
    let pt = text(&run(&h, &["--lang", "pt", "scan"]));
    assert!(
        pt.contains("Conversa: Fix the login") && pt.contains("há 3 meses"),
        "{pt}"
    );
    let s = data(&run(&h, &["scan", "--deleted-projects", "--json"]));
    assert_eq!(s["residues"].as_array().unwrap().len(), 1);
    let id = s["residues"][0]["id"].as_str().unwrap();
    let show = text(&run(&h, &["--lang=en", "show", id]));
    assert!(
        show.contains("can no longer resume") && show.contains(".jsonl"),
        "{show}"
    );
}
#[test]
fn cleaning_needs_a_choice_and_a_yes() {
    let h = sample();
    assert_eq!(run(&h, &["clean"]).status.code(), Some(2));
    assert_eq!(run(&h, &["clean", "--safe"]).status.code(), Some(4));
    assert_eq!(
        run(&h, &["clean", "--agent", "nobody", "--yes"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        run(&h, &["clean", "--agent", "goose", "--yes"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(data(&run(&h, &["quarantine", "--json"])), json!([]));
    let done = data(&run(&h, &["clean", "--safe", "--yes", "--json"]));
    assert_eq!(
        (
            done["bytes"].clone(),
            done["items"].as_array().unwrap().len()
        ),
        (json!(6), 1)
    );
    assert_eq!(run(&h, &["purge", "--all"]).status.code(), Some(4));
    assert_eq!(
        run(&h, &["purge", "--held-for", "3", "--yes"])
            .status
            .code(),
        Some(2)
    );
    assert!(run(&h, &["restore", "--all"]).status.success());
    assert!(exists(&h.at(".codex/cache/a")));
    run(&h, &["clean", "--safe", "--yes"]);
    assert!(run(&h, &["purge", "--all", "--yes"]).status.success());
    assert_eq!(data(&run(&h, &["quarantine", "--json"])), json!([]));
    assert!(!exists(&h.at(".codex/cache/a")));
}
fn talk(h: &Home, args: &[&str], messages: &[Value]) -> Vec<Value> {
    let mut c = cmd(h, args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut i = c.stdin.take().unwrap();
    for m in messages {
        writeln!(i, "{m}").unwrap();
    }
    drop(i);
    let o = c.wait_with_output().unwrap();
    assert!(o.status.success());
    text(&o)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}
fn call(id: u32, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}
#[test]
fn agents_plan_and_apply_but_never_delete() {
    let h = sample();
    let a = talk(
        &h,
        &["mcp"],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "scan", json!({"project": h.at("dev/shop"), "limit": 5})),
            call(4, "plan_cleanup", json!({})),
            call(5, "apply_cleanup", json!({"plan": "made-up"})),
            call(6, "scan", json!({"projct": "typo"})),
            call(7, "purge", json!({})),
            json!({"jsonrpc": "2.0", "id": 8, "method": "resources/list"}),
        ],
    );
    assert_eq!(a.len(), 8);
    assert_eq!(a[0]["result"]["protocolVersion"], "2025-06-18");
    let names: Vec<_> = a[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "scan",
            "explain",
            "plan_cleanup",
            "apply_cleanup",
            "quarantine",
            "restore"
        ]
    );
    let found = &a[2]["result"]["structuredContent"];
    assert_eq!(found["items"][0]["task"], "Fix the login");
    assert_eq!(found["total"]["items"], 1);
    // Without asking for history only the safe level is planned.
    let plan = &a[3]["result"]["structuredContent"];
    assert_eq!(
        (
            plan["items"].as_array().unwrap().len(),
            &plan["items"][0]["kind"]
        ),
        (1, &json!("cache"))
    );
    assert_eq!(a[4]["result"]["isError"], true);
    assert_eq!(a[5]["result"]["isError"], true, "{}", a[5]);
    assert_eq!(a[6]["error"]["code"], -32602);
    assert_eq!(a[7]["error"]["code"], -32601);
    assert!(exists(&h.at(".codex/cache/a")));
}
#[test]
fn a_plan_is_applied_in_the_same_connection_and_undone() {
    use std::io::{BufRead, BufReader};
    let h = sample();
    let mut c = cmd(&h, &["mcp", "--no-titles"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut i = c.stdin.take().unwrap();
    let mut o = BufReader::new(c.stdout.take().unwrap());
    let mut ask = |m: Value| -> Value {
        writeln!(i, "{m}").unwrap();
        let mut l = String::new();
        o.read_line(&mut l).unwrap();
        serde_json::from_str::<Value>(&l).unwrap()["result"]["structuredContent"].clone()
    };
    let plan = ask(call(
        1,
        "plan_cleanup",
        json!({"include_history": true, "deleted_projects": true}),
    ));
    assert_eq!(plan["items"].as_array().unwrap().len(), 1);
    assert!(plan["items"][0]["task"].is_null());
    let done = ask(call(2, "apply_cleanup", json!({"plan": plan["plan"]})));
    let id = done["moved"][0]["quarantine_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        ask(call(3, "quarantine", json!({})))["items"][0]["moved_by"],
        "agent"
    );
    let back = ask(call(4, "restore", json!({"ids": [id]})));
    assert!(
        back["items"][0]["restored"]
            .as_str()
            .unwrap()
            .ends_with(".jsonl")
    );
    drop(ask);
    drop(i);
    assert!(c.wait().unwrap().success());
}
#[test]
fn setup_prints_and_changes_nothing() {
    let h = Home::new();
    let o = run(&h, &["mcp", "--setup"]);
    assert!(text(&o).contains("claude mcp add") && text(&o).contains("codex mcp add"));
    assert_eq!(std::fs::read_dir(&h.places.home).unwrap().count(), 0);
}
