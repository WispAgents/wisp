//! The lines as an outline. They are one flat list: a line is a part of the nearest one above with a lower depth, and
//! whatever moves a line moves its parts with it. Changes are made on a copy, then [`settle`]d and told by [`diff`].

use std::collections::BTreeMap;
use std::ops::Range;

use wisp_pad_api::{DEPTH, Line};

use crate::words::{Kind, kind};

/// Room between two lines, so one can go between them without touching either.
const STEP: f64 = 1024.0;

/// In the order they're shown.
pub fn sort(lines: &mut [Line]) {
    lines.sort_by(|a, b| a.ord.total_cmp(&b.ord).then_with(|| a.id.cmp(&b.id)));
}

#[must_use]
pub fn at(lines: &[Line], id: &str) -> Option<usize> {
    lines.iter().position(|l| l.id == id)
}

/// A line and everything under it.
#[must_use]
pub fn block(lines: &[Line], i: usize) -> Range<usize> {
    let Some(me) = lines.get(i) else { return i..i };
    let more = lines[i + 1..].iter().take_while(|l| l.depth > me.depth).count();
    i..i + 1 + more
}

/// The line this one is a part of.
#[must_use]
pub fn parent(lines: &[Line], i: usize) -> Option<usize> {
    let depth = lines.get(i)?.depth;
    if depth == 0 {
        return None;
    }
    (0..i).rev().find(|k| lines[*k].depth < depth)
}

/// The parts right under a line that are something to do.
#[must_use]
pub fn parts(lines: &[Line], i: usize) -> Vec<usize> {
    let mut low = u8::MAX;
    let under = block(lines, i).skip(1).filter(|k| {
        low = low.min(lines[*k].depth);
        lines[*k].depth == low && kind(&lines[*k]) == Kind::Do
    });
    under.collect()
}

/// The heading a line stands under.
#[must_use]
pub fn heading(lines: &[Line], i: usize) -> Option<usize> {
    (0..i.min(lines.len())).rev().find(|k| kind(&lines[*k]) == Kind::Heading)
}

/// What a line runs as: itself, or the deepest parts it was broken into.
#[must_use]
pub fn leaves(lines: &[Line], i: usize) -> Vec<usize> {
    let under = parts(lines, i);
    if under.is_empty() {
        return if lines.get(i).is_some_and(|l| kind(l) == Kind::Do) { vec![i] } else { Vec::new() };
    }
    under.into_iter().flat_map(|k| leaves(lines, k)).collect()
}

/// One step under the line above it, its parts with it.
pub fn indent(lines: &mut [Line], i: usize) -> bool {
    let b = block(lines, i);
    let deep = lines[b.clone()].iter().map(|l| l.depth).max().unwrap_or(0);
    let room = i > 0 && kind(&lines[i]) != Kind::Heading && kind(&lines[i - 1]) != Kind::Heading;
    if !room || deep >= DEPTH || lines[i].depth > lines[i - 1].depth {
        return false;
    }
    lines[b].iter_mut().for_each(|l| l.depth += 1);
    true
}

/// One step back out. The ones after it that were its equals stay where they are, now under it.
pub fn outdent(lines: &mut [Line], i: usize) -> bool {
    if lines.get(i).is_none_or(|l| l.depth == 0) {
        return false;
    }
    let b = block(lines, i);
    lines[b].iter_mut().for_each(|l| l.depth -= 1);
    true
}

/// Moves a line, its parts with it, before the one that is now at `to` (the end: `lines.len()`), at a depth of its own.
pub fn put(lines: &mut Vec<Line>, i: usize, to: usize, depth: u8) -> bool {
    let b = block(lines, i);
    if b.is_empty() || to > lines.len() || (b.start < to && to < b.end) {
        return false;
    }
    let was = lines[i].depth;
    if (to == b.start || to == b.end) && depth == was {
        return false;
    }
    let mut taken: Vec<Line> = lines.drain(b.clone()).collect();
    let to = if to > b.start { to - taken.len() } else { to };
    for l in &mut taken {
        l.depth = (l.depth - was + depth).min(DEPTH);
    }
    lines.splice(to..to, taken);
    level(lines);
    true
}

/// Past the line above or below that is its equal; at the end of a group it leaves it.
pub fn shift(lines: &mut Vec<Line>, i: usize, down: bool) -> bool {
    let Some(me) = lines.get(i) else { return false };
    let depth = me.depth;
    let b = block(lines, i);
    if down {
        if b.end >= lines.len() {
            return false;
        }
        let after = lines[b.end].depth.min(depth);
        let to = block(lines, b.end).end;
        return put(lines, i, to, after);
    }
    let Some(above) = (0..i).rev().find(|k| lines[*k].depth <= depth) else { return false };
    let to = lines[above].depth;
    put(lines, i, above, to)
}

/// How deep a line dropped before `to` may be: as deep as what it lands under allows, no shallower than what follows.
#[must_use]
pub fn may_be(lines: &[Line], moved: usize, to: usize) -> (u8, u8) {
    let b = block(lines, moved);
    let inside = |k: usize| b.contains(&k);
    let above = (0..to.min(lines.len())).rev().find(|k| !inside(*k));
    let below = (to..lines.len()).find(|k| !inside(*k));
    let most = above.map_or(0, |k| if kind(&lines[k]) == Kind::Heading { 0 } else { (lines[k].depth + 1).min(DEPTH) });
    let least = below.map_or(0, |k| lines[k].depth).min(most);
    if lines.get(moved).is_some_and(|l| kind(l) == Kind::Heading) { (0, 0) } else { (least, most) }
}

/// Every depth one the list can have: a heading's is 0, and nothing is two steps under what's above it.
pub fn level(lines: &mut [Line]) {
    let mut most = 0;
    for l in lines {
        let head = kind(l) == Kind::Heading;
        l.depth = if head { 0 } else { l.depth.min(most).min(DEPTH) };
        most = if head { 0 } else { l.depth + 1 };
    }
}

/// The places of lines that are now in this order, moving as few as can be: the ones in the longest run that is still
/// in order keep theirs.
pub fn settle(lines: &mut [Line]) {
    level(lines);
    let keep = longest(&lines.iter().map(|l| l.ord).collect::<Vec<_>>());
    let mut i = 0;
    while i < lines.len() {
        if keep[i] {
            i += 1;
            continue;
        }
        let end = (i..lines.len()).find(|k| keep[*k]).unwrap_or(lines.len());
        let low = i.checked_sub(1).map(|k| lines[k].ord);
        let high = lines.get(end).map(|l| l.ord);
        let n = count(end - i);
        let (from, step) = match (low, high) {
            (Some(a), Some(b)) => (a, (b - a) / (n + 1.0)),
            (Some(a), None) => (a, STEP),
            (None, Some(b)) => (b - STEP * (n + 1.0), STEP),
            (None, None) => (0.0, STEP),
        };
        for (k, l) in lines[i..end].iter_mut().enumerate() {
            l.ord = step.mul_add(count(k + 1), from);
        }
        i = end;
    }
    // no room left between two: all of them, spaced again
    if lines.windows(2).any(|w| w[0].ord >= w[1].ord || !w[1].ord.is_finite()) {
        for (k, l) in lines.iter_mut().enumerate() {
            l.ord = count(k + 1) * STEP;
        }
    }
}

#[allow(clippy::cast_precision_loss)] // a few thousand lines
fn count(n: usize) -> f64 {
    n as f64
}

/// Which of these are in one of their longest rising runs.
fn longest(all: &[f64]) -> Vec<bool> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; all.len()];
    for (i, x) in all.iter().enumerate() {
        let at = ends.partition_point(|e| all[*e] < *x);
        before[i] = at.checked_sub(1).map(|k| ends[k]);
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut keep = vec![false; all.len()];
    let mut next = ends.last().copied();
    while let Some(i) = next {
        keep[i] = true;
        next = before[i];
    }
    keep
}

/// What to write so the lines that were are the lines there are now.
#[must_use]
pub fn diff(was: &[Line], now: &[Line]) -> (Vec<Line>, Vec<String>) {
    let old: BTreeMap<&str, &Line> = was.iter().map(|l| (l.id.as_str(), l)).collect();
    let new: BTreeMap<&str, &Line> = now.iter().map(|l| (l.id.as_str(), l)).collect();
    let put = now.iter().filter(|l| old.get(l.id.as_str()) != Some(l)).cloned().collect();
    let gone = was.iter().filter(|l| !new.contains_key(l.id.as_str())).map(|l| l.id.clone()).collect();
    (put, gone)
}
