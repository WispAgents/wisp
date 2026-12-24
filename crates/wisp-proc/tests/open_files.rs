#![cfg(unix)]
//! A server started with macOS's 256 open files still takes more connections than that. Alone in its file: the limit
//! is the whole process's.

#[test]
fn more_files_open_than_the_limit_it_was_started_with() {
    let now = wisp_proc::raise_open_files().unwrap();
    assert!(now > 256, "{now}");
    let held: Vec<_> = (0..400).map(|_| std::fs::File::open("/dev/null").unwrap()).collect();
    assert_eq!(held.len(), 400);
    // asked again, it stays
    assert_eq!(wisp_proc::raise_open_files().unwrap(), now);
}
