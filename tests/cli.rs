use assert_cmd::Command;
use predicates::str::contains;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_csv(name: &str, content: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    path.push(format!("equilibria-{name}-{stamp}.csv"));
    fs::write(&path, content).unwrap();
    path
}

#[test]
fn help_lists_subcommands() {
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.arg("--help");
    cmd.assert()
        .success()
        .stdout(contains("divide"))
        .stdout(contains("ledger"));
}

#[test]
fn demo_runs_by_default() {
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.assert()
        .success()
        .stdout(contains("Equilibria sealed-bid division"));
}

#[test]
fn divide_chore_csv_outputs_assignment() {
    let path = temp_csv("chores", "item,Ava,Ben\nDishes,8,2\nLaundry,1,7\n");
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.args(["divide", "--input", path.to_str().unwrap()]);
    cmd.assert()
        .success()
        .stdout(contains("Dishes -> Ben"))
        .stdout(contains("Laundry -> Ava"));
}

#[test]
fn analyze_reports_envy_and_pareto() {
    let path = temp_csv("analyze", "item,Ava,Ben\nDishes,8,2\nLaundry,1,7\n");
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.args(["analyze", "--input", path.to_str().unwrap()]);
    cmd.assert()
        .success()
        .stdout(contains("Envy-free"))
        .stdout(contains("Pareto efficient"));
}

#[test]
fn bargain_recommends_compromise() {
    let path = temp_csv(
        "bargain",
        "item,Ava,Ben\nPizza,10,0\nThai,0,10\nTacos,6,6\n",
    );
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.args(["bargain", "--input", path.to_str().unwrap()]);
    cmd.assert()
        .success()
        .stdout(contains("Recommended option: Tacos"));
}

#[test]
fn ledger_outputs_recommendation() {
    let path = temp_csv(
        "ledger",
        "round,member,utility\n1,Ava,5\n1,Ben,1\n2,Ava,4\n2,Ben,2\n",
    );
    let mut cmd = Command::cargo_bin("equilibria").unwrap();
    cmd.args(["ledger", "--input", path.to_str().unwrap()]);
    cmd.assert().success().stdout(contains("Recommendation:"));
}
