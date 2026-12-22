//! Times as people say them, on this computer's own clock.

use rune::LocalTime;

const DAY: i64 = 86_400_000;
const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// When a task saved for later comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    Tonight,
    Tomorrow,
    NextWeek,
    /// only when you say
    Never,
}

pub const BACKS: [(Back, &str); 4] =
    [(Back::Tonight, "Tonight"), (Back::Tomorrow, "Tomorrow"), (Back::NextWeek, "Next week"), (Back::Never, "Until I bring it back")];

/// Days since 1970-01-01 on that clock.
fn day(t: &LocalTime, ms: i64) -> i64 {
    (ms + i64::from(t.offset) * 1000).div_euclid(DAY)
}

/// 1970-01-01 was a Thursday; 0 is Monday.
fn weekday(day: i64) -> usize {
    usize::try_from((day + 3).rem_euclid(7)).unwrap_or(0)
}

/// `hour`:00 on that day, in ms.
fn at_hour(day: i64, hour: i64, now: &LocalTime) -> i64 {
    let guess = day * DAY + hour * 3_600_000 - i64::from(now.offset) * 1000;
    // the clocks may change before then: that day's own offset
    let there = LocalTime::at(guess);
    guess + i64::from(now.offset - there.offset) * 1000
}

/// The moment a choice means, from `now`. Tonight past seven means in two hours.
#[must_use]
pub fn back_at(b: Back, now: i64) -> Option<i64> {
    let t = LocalTime::at(now);
    let today = day(&t, now);
    match b {
        Back::Tonight => {
            let seven = at_hour(today, 19, &t);
            Some(if seven - now < 600_000 { now + 7_200_000 } else { seven })
        }
        Back::Tomorrow => Some(at_hour(today + 1, 9, &t)),
        Back::NextWeek => {
            let to_monday = 7 - i64::try_from(weekday(today)).unwrap_or(0);
            Some(at_hour(today + to_monday, 9, &t))
        }
        Back::Never => None,
    }
}

/// Eight the next morning.
#[must_use]
pub fn morning(now: i64) -> i64 {
    let t = LocalTime::at(now);
    at_hour(day(&t, now) + 1, 8, &t)
}

/// "Today at 19:00", "Tomorrow at 9:00", "Monday at 9:00", "12/3 at 9:00".
#[must_use]
pub fn said(at: i64, now: i64) -> String {
    let (t, n) = (LocalTime::at(at), LocalTime::at(now));
    let d = day(&t, at);
    let clock = format!("{}:{:02}", t.hour, t.minute);
    match d - day(&n, now) {
        0 if t.hour >= 18 => format!("Tonight at {clock}"),
        0 => format!("Today at {clock}"),
        1 => format!("Tomorrow at {clock}"),
        2..7 => format!("{} at {clock}", NAMES[weekday(d)]),
        _ => format!("{}/{} at {clock}", t.day, t.month),
    }
}

/// The clock time alone: when you sent something.
#[must_use]
pub fn clock(at: i64) -> String {
    let t = LocalTime::at(at);
    format!("{}:{:02}", t.hour, t.minute)
}

#[cfg(test)]
mod tests {
    use super::{Back, back_at, day, said, weekday};
    use rune::LocalTime;

    #[test]
    fn a_task_comes_back_at_a_time_people_would_say() {
        // every hour of ten days, so the weekday, the end of a month and seven in the evening all come by
        for h in 0..240 {
            let now = 1_798_000_000_000 + h * 3_600_000;
            for b in [Back::Tonight, Back::Tomorrow, Back::NextWeek] {
                let at = back_at(b, now).unwrap();
                assert!(at > now, "{b:?} is ahead");
                let t = LocalTime::at(at);
                match b {
                    Back::Tomorrow => {
                        assert_eq!((t.hour, t.minute), (9, 0));
                        assert_eq!(said(at, now), "Tomorrow at 9:00");
                    }
                    Back::NextWeek => {
                        assert_eq!((t.hour, weekday(day(&t, at))), (9, 0), "a Monday");
                        assert!(at - now <= 8 * 86_400_000);
                    }
                    _ => assert!(at - now <= 19 * 3_600_000),
                }
            }
        }
        assert_eq!(back_at(Back::Never, 1), None);
        assert_eq!(weekday(0), 3, "1970 began on a Thursday");
    }
}
