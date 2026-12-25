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
    /// a time you typed
    At(i64),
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
    at_minute(day, hour * 60, now)
}

fn at_minute(day: i64, minute: i64, now: &LocalTime) -> i64 {
    let guess = day * DAY + minute * 60_000 - i64::from(now.offset) * 1000;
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
        Back::At(at) => Some(at),
        Back::Never => None,
    }
}

/// How long a word like `2h` or `30 minutes` is, in minutes.
fn unit(w: &str) -> Option<i64> {
    Some(match w {
        "m" | "min" | "mins" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hour" | "hours" => 60,
        "d" | "day" | "days" => 1440,
        "w" | "week" | "weeks" => 10_080,
        _ => return None,
    })
}

/// `15:00`, `9am`, `9:30 pm`, `noon`: minutes into the day. A bare number is one only after a day was said.
fn minutes(w: &str, bare: bool) -> Option<i64> {
    match w {
        "noon" => return Some(720),
        "midnight" => return Some(0),
        "morning" => return Some(540),
        "afternoon" => return Some(840),
        "evening" => return Some(1140),
        _ => {}
    }
    let half = w.strip_suffix("pm").map(|x| (x, 12)).or_else(|| w.strip_suffix("am").map(|x| (x, 0)));
    let (num, add) = half.unwrap_or((w, 0));
    let (h, m) = num.split_once(':').or_else(|| (bare || half.is_some()).then_some((num, "0")))?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    let h = if half.is_some() { (1..=12).contains(&h).then_some(h % 12 + add)? } else { h };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// The day a year, month and day fall on, since 1970-01-01.
fn civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, moy) = (y.div_euclid(400), (m + 9) % 12);
    let yoe = y - era * 400;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * moy + 2) / 5 + d - 1 - 719_468
}

/// A date (`2026-12-24`).
fn date(w: &str) -> Option<i64> {
    let p: Vec<i64> = w.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d] = p[..] else { return None };
    ((2000..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then(|| civil(y, m, d))
}

/// The moment typed words mean, None while they don't say one that's ahead: `in 2 hours`, `30m`, `15:00`, `tomorrow
/// at 9am`, `friday 8:30`, `next week`, `2026-12-24 10:00`.
#[must_use]
pub fn read(words: &str, now: i64) -> Option<i64> {
    let t = LocalTime::at(now);
    let today = day(&t, now);
    let (mut on, mut at, mut plus) = (None, None, 0);
    let mut l: Vec<String> = Vec::new();
    for w in words.to_lowercase().replace(',', " ").split_whitespace() {
        // `2h` is `2 h`; `9 pm` is `9pm`
        let cut = w.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        if cut > 0 && unit(&w[cut..]).is_some() {
            l.extend([w[..cut].to_owned(), w[cut..].to_owned()]);
        } else if let (true, Some(last)) = (matches!(w, "am" | "pm"), l.last_mut()) {
            last.push_str(w);
        } else {
            l.push(w.to_owned());
        }
    }
    let mut i = 0;
    while i < l.len() {
        let w = l[i].as_str();
        let n = if matches!(w, "a" | "an" | "one") { Some(1) } else { w.parse::<i64>().ok().filter(|n| (0..100_000).contains(n)) };
        if let (Some(n), Some(u)) = (n, l.get(i + 1).and_then(|x| unit(x))) {
            plus += n * u;
            i += 2;
            continue;
        }
        i += 1;
        if matches!(w, "in" | "at" | "on" | "the" | "this" | "next" | "from" | "now" | "and") {
            continue;
        }
        let named = NAMES.iter().position(|x| w.len() >= 3 && x.to_lowercase().starts_with(w)).and_then(|x| i64::try_from(x).ok());
        let back = i64::try_from(weekday(today)).unwrap_or(0);
        match w {
            "today" => on = Some(today),
            "tonight" => (on, at) = (Some(today), at.or(Some(1140))),
            "tomorrow" | "tmr" => on = Some(today + 1),
            "week" => on = Some(today + 7 - back),
            _ if named.is_some() => on = named.map(|d| today + (d - back - 1).rem_euclid(7) + 1),
            _ if date(w).is_some() => on = date(w),
            _ => at = Some(minutes(w, on.is_some())?),
        }
    }
    let when = match (plus, on, at) {
        (1.., None, None) => now + plus * 60_000,
        (0, Some(d), m) => at_minute(d, m.unwrap_or(540), &t),
        (0, None, Some(m)) => Some(at_minute(today, m, &t)).filter(|x| *x > now).unwrap_or_else(|| at_minute(today + 1, m, &t)),
        _ => return None,
    };
    (when > now).then_some(when)
}

/// The time a prompt begins with (or ends with, after "remind me"), what's left of it, and whether it's a reminder. Only
/// a whole phrase counts: "make the cron run at 2pm" is just a prompt, and nothing waits on a guess.
#[must_use]
pub fn lead(text: &str, now: i64) -> Option<(i64, String, bool)> {
    let tidy = |x: &str| x.trim_matches(|c: char| c.is_whitespace() || ",.:;-\u{2013}\u{2014}".contains(c)).to_owned();
    let words: Vec<(usize, &str)> = text.split_whitespace().map(|w| (w.as_ptr() as usize - text.as_ptr() as usize, w)).collect();
    let low = text.to_lowercase();
    let remind = |t: &str| {
        let l = t.to_lowercase();
        let r = l.strip_prefix("remind me")?.trim_start();
        let r = ["to ", "about ", "that ", "of "].iter().find_map(|x| r.strip_prefix(x)).unwrap_or(r);
        t.get(t.len() - r.len()..).map(str::to_owned)
    };
    for n in (1..=words.len().min(7)).rev() {
        let end = words[n - 1].0 + words[n - 1].1.len();
        let Some(at) = phrase(tidy(&text[..end]).as_str(), now) else { continue };
        let rest = tidy(&text[end..]);
        let back = remind(&rest);
        let is = back.is_some();
        let rest = tidy(&back.unwrap_or(rest));
        return (!rest.is_empty()).then_some((at, rest, is));
    }
    let body = remind(text.trim()).filter(|_| low.trim_start().starts_with("remind me"))?;
    let starts: Vec<usize> = body.split_whitespace().map(|w| w.as_ptr() as usize - body.as_ptr() as usize).collect();
    starts.into_iter().skip(1).find_map(|i| Some((phrase(&tidy(&body[i..]), now)?, tidy(&body[..i]), true)))
}

/// A whole phrase that says a time as people begin a sentence with one: "in 2 hours", "tomorrow at 9", "on Monday",
/// "Monday at 9", "at 14:00".
fn phrase(p: &str, now: i64) -> Option<i64> {
    let l = p.to_lowercase();
    let w: Vec<&str> = l.split_whitespace().collect();
    let day = |x: &str| NAMES.iter().any(|n| n.eq_ignore_ascii_case(x));
    let ok = match w[..] {
        ["in", n, u] => unit(u).is_some() && (n.parse::<f64>().is_ok() || matches!(n, "a" | "an")),
        ["in", "half", "an", "hour"] => return Some(now + 1_800_000),
        ["in", x] => x.ends_with(char::is_alphabetic) && x.starts_with(|c: char| c.is_ascii_digit()),
        ["at", _] | ["at", _, "am" | "pm"] | ["tomorrow" | "tonight"] | ["tomorrow" | "tonight", "at", ..] => true,
        ["tomorrow", x] => x.starts_with(|c: char| c.is_ascii_digit()),
        ["on", d] | ["on", d, ..] | [d, "at", ..] => day(d),
        _ => false,
    };
    read(&l, now).filter(|_| ok && w.len() < 6)
}

/// Eight the next morning.
#[must_use]
pub fn morning(now: i64) -> i64 {
    let t = LocalTime::at(now);
    at_hour(day(&t, now) + 1, 8, &t)
}

/// Whether Settings has the 12-hour clock on.
static TWELVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn twelve(on: bool) {
    TWELVE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether this browser's language writes hours to 12, asked once.
#[cfg(target_arch = "wasm32")]
pub fn system_twelve() -> bool {
    static SYSTEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SYSTEM.get_or_init(|| {
        let speaks = web_sys::window().and_then(|w| w.navigator().language()).filter(|x| !x.is_empty());
        let now = js_sys::Date::new_0().to_locale_time_string(speaks.as_deref().unwrap_or("en-GB"));
        String::from(now).to_lowercase().trim_end().ends_with('m')
    })
}

/// Whether this computer's own clock is a 12-hour one, asked once.
#[cfg(not(target_arch = "wasm32"))]
pub fn system_twelve() -> bool {
    static SYSTEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // every test shares one clock, and any that draws the app sets it: never from the computer they run on
    if cfg!(test) {
        return false;
    }
    *SYSTEM.get_or_init(|| {
        let read = |k: &str| {
            let out = std::process::Command::new("defaults").args(["read", "-g", k]).output().ok().filter(|o| o.status.success())?;
            Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
        };
        let mac = cfg!(target_os = "macos");
        if mac && read("AppleICUForce24HourTime").as_deref() == Some("1") {
            return false;
        }
        let place = if mac { read("AppleLocale") } else { std::env::var("LC_TIME").or_else(|_| std::env::var("LANG")).ok() };
        let place = place.unwrap_or_default();
        ["_US", "_CA", "_AU", "_NZ", "_IN", "_PH"].iter().any(|x| place.contains(x)) && !place.starts_with("fr")
    })
}

/// An hour and a minute the way you read a clock.
#[must_use]
pub fn hour(h: u32, m: u32) -> String {
    if !TWELVE.load(std::sync::atomic::Ordering::Relaxed) {
        return format!("{h}:{m:02}");
    }
    let half = if h % 24 < 12 { "am" } else { "pm" };
    let h = if h.is_multiple_of(12) { 12 } else { h % 12 };
    if m == 0 { format!("{h}{half}") } else { format!("{h}:{m:02}{half}") }
}

/// "Today at 19:00", "Tomorrow at 9:00", "Monday at 9:00", "12/3 at 9:00".
#[must_use]
pub fn said(at: i64, now: i64) -> String {
    let (t, n) = (LocalTime::at(at), LocalTime::at(now));
    let d = day(&t, at);
    let clock = clock(at);
    match d - day(&n, now) {
        0 if t.hour >= 18 => format!("Tonight at {clock}"),
        0 => format!("Today at {clock}"),
        1 => format!("Tomorrow at {clock}"),
        2..7 => format!("{} at {clock}", NAMES[weekday(d)]),
        _ => format!("{}/{} at {clock}", t.day, t.month),
    }
}

/// The heading something from then goes under: today, this week, or its month.
#[must_use]
pub fn group(at: i64, now: i64) -> String {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (t, n) = (LocalTime::at(at), LocalTime::at(now));
    match day(&n, now) - day(&t, at) {
        ..=0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..7 => "This week".to_owned(),
        _ => {
            let m = usize::try_from(t.month).unwrap_or(1).clamp(1, 12);
            if t.year == n.year { MONTHS[m - 1].to_owned() } else { format!("{} {}", MONTHS[m - 1], t.year) }
        }
    }
}

/// When something began, as short as it stays clear: "9:12", "Yesterday", "Monday", "3/12".
#[must_use]
pub fn began(at: i64, now: i64) -> String {
    let (t, n) = (LocalTime::at(at), LocalTime::at(now));
    let d = day(&t, at);
    match day(&n, now) - d {
        ..=0 => clock(at),
        1 => "Yesterday".to_owned(),
        2..7 => NAMES[weekday(d)].to_owned(),
        _ => format!("{}/{}", t.day, t.month),
    }
}

/// The clock time alone: when you sent something.
#[must_use]
pub fn clock(at: i64) -> String {
    let t = LocalTime::at(at);
    hour(t.hour, t.minute)
}

impl crate::state::App {
    /// Times are said the way Settings has them.
    pub fn read_clock(&self) {
        twelve(match self.conf("settings.timeFormat").as_str() {
            Some("12-hour") => true,
            Some("24-hour") => false,
            _ => system_twelve(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Back, back_at, civil, day, read, said, weekday};
    use rune::LocalTime;

    #[test]
    fn what_began_today_has_its_hour_and_what_is_older_its_day() {
        const DAY: i64 = 86_400_000;
        let now = 1_798_000_000_000;
        let ago = |days: i64| super::began(now - days * DAY, now);
        assert_eq!(ago(0), super::clock(now));
        assert_eq!(ago(1), "Yesterday");
        assert!(super::NAMES.contains(&ago(3).as_str()), "{}", ago(3));
        assert!(ago(7).contains('/') && ago(40).contains('/'), "a week ago is a date: its day's name is today's");
    }

    #[test]
    fn typed_times_are_read_as_they_are_said() {
        let now = 1_798_000_000_000;
        let at = |w: &str| read(w, now).map(|x| said(x, now));
        assert_eq!(read("in 2 hours", now), Some(now + 7_200_000));
        assert_eq!(read("1h 30m", now), Some(now + 5_400_000));
        assert_eq!(read("an hour", now), Some(now + 3_600_000));
        assert_eq!(at("tomorrow at 9am").as_deref(), Some("Tomorrow at 9:00"));
        assert_eq!(at("tomorrow 9 pm").as_deref(), Some("Tomorrow at 21:00"));
        assert_eq!(at("Tomorrow").as_deref(), Some("Tomorrow at 9:00"));
        assert_eq!(read("next week", now), back_at(Back::NextWeek, now));
        assert_eq!(read("next monday", now), back_at(Back::NextWeek, now));
        assert!(read("15:00", now).is_some_and(|x| x > now && x - now <= 86_400_000 && LocalTime::at(x).hour == 15));
        assert!(read("2027-01-04 10:30", now).is_some_and(|x| (LocalTime::at(x).day, LocalTime::at(x).minute) == (4, 30)));
        for bad in ["", "soon", "25:00", "13pm", "9", "2020-01-01", "tomorrow maybe", "2 hours tomorrow"] {
            assert_eq!(read(bad, now), None, "{bad}");
        }
        assert_eq!((civil(1970, 1, 1), civil(2000, 3, 1)), (0, 11_017));
    }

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
