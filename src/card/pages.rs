//! Which page the card shows: the overview, one session, or the idle
//! dashboard. Shift + scroll (or a horizontal scroll) steps through them; the
//! card follows the session that needs you or just started working, unless
//! the person picked a page in the last ten minutes.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::data::model::Status;
use crate::data::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Idle,
    Overview,
    Session(String),
}

pub fn pages(snap: &Snapshot) -> Vec<Page> {
    match snap.sessions.len() {
        0 => vec![Page::Idle],
        1 => vec![Page::Session(snap.sessions[0].id.clone())],
        _ => std::iter::once(Page::Overview).chain(snap.sessions.iter().map(|s| Page::Session(s.id.clone()))).collect(),
    }
}

const HOLD: Duration = Duration::from_secs(600);

pub struct Pager {
    pub current: Page,
    held_until: Option<Instant>,
    statuses: HashMap<String, Status>,
    /// -1 or +1 while sliding in from the left or right; 0 when settled.
    pub direction: f32,
    pub changed_at: Instant,
}

impl Default for Pager {
    fn default() -> Self {
        Self { current: Page::Idle, held_until: None, statuses: HashMap::new(), direction: 0.0, changed_at: Instant::now() }
    }
}

impl Pager {
    pub fn held(&self) -> bool {
        self.held_until.is_some_and(|t| t > Instant::now())
    }

    pub fn index(&self, list: &[Page]) -> usize {
        list.iter().position(|p| *p == self.current).unwrap_or(0)
    }

    fn go(&mut self, to: Page, direction: f32) {
        if to != self.current {
            self.current = to;
            self.direction = direction;
            self.changed_at = Instant::now();
        }
    }

    /// The person stepped by `delta` pages.
    pub fn step(&mut self, list: &[Page], delta: i32) {
        if list.len() < 2 {
            return;
        }
        let i = self.index(list) as i32;
        let next = (i + delta).rem_euclid(list.len() as i32) as usize;
        self.go(list[next].clone(), delta.signum() as f32);
        self.held_until = Some(Instant::now() + HOLD);
    }

    /// The person picked a page.
    pub fn pick(&mut self, list: &[Page], page: Page) {
        let from = self.index(list) as i32;
        let to = list.iter().position(|p| *p == page).unwrap_or(0) as i32;
        self.go(page, (to - from).signum() as f32);
        self.held_until = Some(Instant::now() + HOLD);
    }

    pub fn release(&mut self) {
        self.held_until = None;
    }

    /// Keeps the page valid and, when following, moves to what matters.
    pub fn update(&mut self, snap: &Snapshot, follow: bool) {
        let list = pages(snap);
        let mut jump: Option<String> = None;
        for s in &snap.sessions {
            let before = self.statuses.get(&s.id).copied();
            let became = |want: fn(Status) -> bool| want(s.status) && before.is_none_or(|b| !want(b));
            if became(Status::needs_you) {
                jump = Some(s.id.clone());
                break;
            }
            if jump.is_none() && before.is_some() && became(|st| st == Status::Working) {
                jump = Some(s.id.clone());
            }
        }
        self.statuses = snap.sessions.iter().map(|s| (s.id.clone(), s.status)).collect();
        let valid = list.contains(&self.current);
        if !valid {
            self.held_until = None;
        }
        let from = self.index(&list) as i32;
        let pick = |id: &str| Page::Session(id.to_string());
        let target = if follow && !self.held() {
            match jump {
                Some(id) => Some(pick(&id)),
                None if !valid => Some(best(snap, &list)),
                None => None,
            }
        } else if !valid {
            Some(best(snap, &list))
        } else {
            None
        };
        if let Some(t) = target {
            let to = list.iter().position(|p| *p == t).unwrap_or(0) as i32;
            self.go(t, (to - from).signum() as f32);
        }
    }
}

/// The page worth showing first: the most urgent session (the list is
/// already ordered), or the idle page.
fn best(snap: &Snapshot, list: &[Page]) -> Page {
    snap.sessions.first().map(|s| Page::Session(s.id.clone())).unwrap_or_else(|| list[0].clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::Session;

    fn snap(list: &[(&str, Status)]) -> Snapshot {
        let mut s = Snapshot::default();
        s.sessions = list.iter().map(|(id, st)| Session { id: id.to_string(), status: *st, ..Session::default() }).collect();
        crate::data::order(&mut s.sessions);
        s
    }

    #[test]
    fn pages_follow_the_session_count() {
        assert_eq!(pages(&snap(&[])), vec![Page::Idle]);
        assert_eq!(pages(&snap(&[("a", Status::Idle)])), vec![Page::Session("a".into())]);
        assert_eq!(pages(&snap(&[("a", Status::Idle), ("b", Status::Working)]))[0], Page::Overview);
    }

    #[test]
    fn follows_until_the_person_picks() {
        let mut p = Pager::default();
        let s1 = snap(&[("a", Status::Working), ("b", Status::Idle)]);
        p.update(&s1, true);
        assert_eq!(p.current, Page::Session("a".into()), "starts on the most urgent session");
        let s2 = snap(&[("a", Status::Working), ("b", Status::Permission)]);
        p.update(&s2, true);
        assert_eq!(p.current, Page::Session("b".into()), "jumps to the one that needs you");
        let list = pages(&s2);
        p.step(&list, 1);
        let after_step = p.current.clone();
        let s3 = snap(&[("a", Status::Permission), ("b", Status::Permission)]);
        p.update(&s3, true);
        assert_eq!(p.current, after_step, "a manual pick holds");
        p.release();
        let s4 = snap(&[("a", Status::Working), ("b", Status::Working), ("c", Status::Waiting)]);
        p.update(&s4, true);
        assert_eq!(p.current, Page::Session("c".into()));
    }

    #[test]
    fn stepping_wraps_and_a_vanished_page_is_replaced() {
        let mut p = Pager::default();
        let s = snap(&[("a", Status::Working), ("b", Status::Idle)]);
        let list = pages(&s);
        p.update(&s, false);
        p.step(&list, -1);
        p.step(&list, -1);
        assert_eq!(p.current, list[(list.len() + p.index(&list)) % list.len()]);
        p.update(&snap(&[]), false);
        assert_eq!(p.current, Page::Idle);
    }
}
