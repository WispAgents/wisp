//! A task's second shell or preview, and those after it (ADR-0240): `<task>~2`, `<task>~3`… name them wherever a
//! terminal's id goes. A wisp from before knows no such task and says so; it never takes one for the first.

/// The task a terminal's or a preview's id is of: itself, without which one of the task's it is.
#[must_use]
pub fn task(id: &str) -> &str {
    match id.rsplit_once('~') {
        Some((task, n)) if !task.is_empty() && matches!(n.len(), 1 | 2) && n.bytes().all(|b| b.is_ascii_digit()) => task,
        _ => id,
    }
}

#[cfg(test)]
mod tests {
    use super::task;

    #[test]
    fn a_second_shell_is_its_tasks_and_nothing_else_is_cut() {
        assert_eq!(["t1", "t1~2", "t1~12"].map(task), ["t1"; 3]);
        for id in ["t1~", "~2", "t1~x", "t1~123", "a~b"] {
            assert_eq!(task(id), id);
        }
    }
}
