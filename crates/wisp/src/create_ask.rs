//! `wisp create`'s questions in a terminal, as `npm create vite` asks them: a list picked with the arrow keys (or
//! its number), a line of text with its default, a yes/no. Everything is drawn on stderr, so stdout stays the result.

use std::io::{BufRead as _, IsTerminal as _, Write as _};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal;
use wisp_cli_core::term::{BOLD, CYAN, DIM, GREEN, paint};

use crate::client::{CliError, Result};

/// Whether there's someone to ask: stdin and stderr are a terminal.
pub fn can_ask() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn done_line(q: &str, a: &str) {
    let st = crate::cli::style();
    eprintln!("{} {} {}", paint(&st, GREEN, "✔"), paint(&st, BOLD, q), paint(&st, CYAN, a));
}

/// One of `items` (label, hint): ↑/↓ (or k/j) and Enter, or its number. Its index.
pub fn pick(q: &str, items: &[(String, String)], default: usize) -> Result<usize> {
    let st = crate::cli::style();
    let mut at = default.min(items.len().saturating_sub(1));
    let mut err = std::io::stderr();
    let draw = |at: usize, again: bool| {
        let mut e = std::io::stderr();
        if again {
            // back to the question's line, then each line cleared as it's drawn again
            let _ = write!(e, "\x1b[{}A", items.len() + 1);
        }
        let _ = writeln!(e, "\x1b[2K{} {}  {}", paint(&st, CYAN, "?"), paint(&st, BOLD, q), paint(&st, DIM, "↑↓ Enter"));
        for (i, (label, hint)) in items.iter().enumerate() {
            let hint = if hint.is_empty() { String::new() } else { format!("  {}", paint(&st, DIM, hint)) };
            let line = if i == at { format!("{} {}", paint(&st, CYAN, "❯"), paint(&st, CYAN, label)) } else { format!("  {label}") };
            let _ = writeln!(e, "\x1b[2K  {line}{hint}");
        }
        let _ = e.flush();
    };
    draw(at, false);
    terminal::enable_raw_mode()?;
    let chosen = keys(&mut at, items.len(), &|a| {
        let _ = terminal::disable_raw_mode();
        draw(a, true);
        let _ = terminal::enable_raw_mode();
    });
    let _ = terminal::disable_raw_mode();
    // the list folds into one answered line
    let _ = write!(err, "\x1b[{}A\x1b[0J", items.len() + 1);
    let i = chosen?;
    done_line(q, &items[i].0);
    Ok(i)
}

/// Reads keys until one picks: the index, or cancelled on Ctrl-C / Esc.
fn keys(at: &mut usize, n: usize, redraw: &dyn Fn(usize)) -> Result<usize> {
    loop {
        let Event::Key(k) = event::read()? else { continue };
        if k.kind != KeyEventKind::Press {
            continue;
        }
        match k.code {
            KeyCode::Enter => return Ok(*at),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Err(CliError::said("cancelled")),
            KeyCode::Esc => return Err(CliError::said("cancelled")),
            KeyCode::Up | KeyCode::Char('k') => *at = (*at + n - 1) % n,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => *at = (*at + 1) % n,
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let i = c.to_digit(10).and_then(|d| usize::try_from(d).ok()).unwrap_or(0);
                if (1..=n).contains(&i) {
                    return Ok(i - 1);
                }
                continue;
            }
            _ => continue,
        }
        redraw(*at);
    }
}

fn line() -> Result<String> {
    let mut s = String::new();
    if std::io::stdin().lock().read_line(&mut s)? == 0 {
        // end of input (Ctrl-D): nobody is answering
        return Err(CliError::said("cancelled"));
    }
    Ok(s.trim().to_owned())
}

/// A line of text; Enter keeps `default`.
pub fn text(q: &str, default: Option<&str>) -> Result<String> {
    let st = crate::cli::style();
    let d = default.map(|d| format!(" {}", paint(&st, DIM, &format!("({d})")))).unwrap_or_default();
    eprint!("{} {}{d} {} ", paint(&st, CYAN, "?"), paint(&st, BOLD, q), paint(&st, DIM, "›"));
    let _ = std::io::stderr().flush();
    let typed = line()?;
    let a = if typed.is_empty() { default.unwrap_or_default().to_owned() } else { typed };
    eprint!("\x1b[1A\x1b[2K");
    done_line(q, &a);
    Ok(a)
}

/// Yes or no; Enter is `yes_by_default`.
pub fn yes(q: &str, yes_by_default: bool) -> Result<bool> {
    let st = crate::cli::style();
    eprint!("{} {} {} ", paint(&st, CYAN, "?"), paint(&st, BOLD, q), paint(&st, DIM, if yes_by_default { "(Y/n)" } else { "(y/N)" }));
    let _ = std::io::stderr().flush();
    let a = line()?.to_lowercase();
    let y = if a.is_empty() { yes_by_default } else { matches!(a.as_str(), "y" | "yes") };
    eprint!("\x1b[1A\x1b[2K");
    done_line(q, if y { "yes" } else { "no" });
    Ok(y)
}
