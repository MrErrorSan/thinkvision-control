//! the crash marker.

use super::*;
use crate::crash::Marker;

/// A marker as another process with this pid would leave it.
fn other_process_marker(dir: &Path, pid: u32, operation: &str) {
    std::fs::write(dir.join(format!("risky-operation-pid-{pid}.txt")), operation).unwrap();
}

fn operations(dir: &Path, is_alive: impl Fn(u32) -> bool) -> Vec<String> {
    Marker::left_over(dir, is_alive).into_iter().map(|l| l.operation).collect()
}

#[test]
fn marker_left_over_names_the_unfinished_operation() {
    let dir = TempDir::new();
    assert!(operations(dir.path(), |_| false).is_empty());

    other_process_marker(dir.path(), 4_000_000_001, "finder snapshot");
    let left = Marker::left_over(dir.path(), |_| false);
    assert_eq!(left.iter().map(|l| l.operation.as_str()).collect::<Vec<_>>(), ["finder snapshot"]);

    left[0].clear();
    assert!(operations(dir.path(), |_| false).is_empty());
}

#[test]
fn marker_is_removed_after_the_operation() {
    let dir = TempDir::new();
    let marker = Marker::new(dir.path());
    marker.arm("capability read");
    assert!(dir.path().join(format!("risky-operation-pid-{}.txt", std::process::id())).exists());
    marker.disarm();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_marker_of_a_running_process_or_this_one_is_not_a_crash() {
    let dir = TempDir::new();
    other_process_marker(dir.path(), 4_000_000_002, "capability read");
    Marker::new(dir.path()).arm("capability read");

    assert!(operations(dir.path(), |pid| pid == 4_000_000_002).is_empty());
    assert_eq!(operations(dir.path(), |_| false), ["capability read"]);
}

#[test]
fn a_marker_without_an_owner_is_a_crash() {
    let dir = TempDir::new();
    std::fs::write(dir.path().join("risky-operation.txt"), "capability read").unwrap();
    assert_eq!(operations(dir.path(), |_| true), ["capability read"]);
}

#[test]
fn a_finished_connect_leaves_no_marker() {
    let dir = TempDir::new();
    let h = Harness::new(&FakeLink::new(), dir.path());
    h.connect();
    h.run(Command::FinderSnapshot);
    assert_eq!(h.link.state().capability_reads, 1);
    assert!(operations(dir.path(), |_| false).is_empty());
    assert!(!dir.path().join(format!("risky-operation-pid-{}.txt", std::process::id())).exists());
}
