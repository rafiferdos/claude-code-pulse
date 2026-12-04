//! Sounds: short tones synthesized into WAV in memory (no audio files to
//! ship or license), played with PlaySoundW. Plus the tracker that turns
//! session changes into sound events.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::data::model::{Session, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Permission,
    Question,
    Finished,
    StepDone,
    PlanDone,
    Error,
    Stuck,
    AgentStart,
    AgentDone,
    Limit,
    SessionStart,
    Nudge,
}

impl Event {
    pub const ALL: [Event; 12] = [
        Event::Permission,
        Event::Question,
        Event::Nudge,
        Event::Finished,
        Event::StepDone,
        Event::PlanDone,
        Event::Error,
        Event::Stuck,
        Event::AgentStart,
        Event::AgentDone,
        Event::Limit,
        Event::SessionStart,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Event::Permission => "Needs your permission",
            Event::Question => "Asks you a question",
            Event::Nudge => "Still waiting (reminder)",
            Event::Finished => "Turn finished",
            Event::StepDone => "Plan step done",
            Event::PlanDone => "Whole plan done",
            Event::Error => "A tool failed",
            Event::Stuck => "Looks stuck",
            Event::AgentStart => "Subagent started",
            Event::AgentDone => "Subagent finished",
            Event::Limit => "Plan usage at 80% / 95%",
            Event::SessionStart => "New session",
        }
    }

    /// Needs the person: these still play in Focus mode.
    pub fn urgent(self) -> bool {
        matches!(self, Event::Permission | Event::Question | Event::Nudge | Event::Stuck)
    }

    /// Off unless turned on: these happen a lot.
    pub fn chatty(self) -> bool {
        matches!(self, Event::StepDone | Event::AgentStart | Event::AgentDone | Event::SessionStart)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pack {
    #[default]
    Chimes,
    Glass,
    Arcade,
    Marimba,
    Clicks,
    Windows,
}

impl Pack {
    pub const ALL: [Pack; 6] = [Pack::Chimes, Pack::Glass, Pack::Arcade, Pack::Marimba, Pack::Clicks, Pack::Windows];
    pub fn label(self) -> &'static str {
        match self {
            Pack::Chimes => "Soft chimes",
            Pack::Glass => "Glass",
            Pack::Arcade => "Arcade 8-bit",
            Pack::Marimba => "Marimba",
            Pack::Clicks => "Minimal clicks",
            Pack::Windows => "Windows sounds",
        }
    }
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
    Square,
}

/// (semitones from A4, start s, length s)
type Note = (i32, f32, f32);

fn tune(e: Event) -> &'static [Note] {
    match e {
        Event::Permission => &[(3, 0.0, 0.18), (7, 0.12, 0.18), (10, 0.24, 0.35)],
        Event::Question => &[(7, 0.0, 0.16), (3, 0.12, 0.16), (10, 0.24, 0.3)],
        Event::Nudge => &[(10, 0.0, 0.12), (10, 0.18, 0.2)],
        Event::Finished => &[(-2, 0.0, 0.2), (2, 0.1, 0.2), (5, 0.2, 0.2), (10, 0.3, 0.45)],
        Event::StepDone => &[(5, 0.0, 0.12), (10, 0.07, 0.2)],
        Event::PlanDone => &[(-2, 0.0, 0.15), (2, 0.1, 0.15), (5, 0.2, 0.15), (10, 0.3, 0.15), (14, 0.4, 0.5)],
        Event::Error => &[(-4, 0.0, 0.2), (-9, 0.16, 0.35)],
        Event::Stuck => &[(0, 0.0, 0.25), (-1, 0.28, 0.25), (0, 0.56, 0.3)],
        Event::AgentStart => &[(7, 0.0, 0.1), (12, 0.06, 0.14)],
        Event::AgentDone => &[(12, 0.0, 0.1), (7, 0.06, 0.16)],
        Event::Limit => &[(-5, 0.0, 0.3), (-5, 0.4, 0.3)],
        Event::SessionStart => &[(0, 0.0, 0.14), (7, 0.1, 0.25)],
    }
}

const RATE: u32 = 22_050;

/// A mono 16-bit WAV of `notes` in the pack's voice, at `volume` 0..1.
fn synth(pack: Pack, notes: &[Note], volume: f32) -> Vec<u8> {
    let (wave, attack, release, octave) = match pack {
        Pack::Chimes => (Wave::Sine, 0.005, 0.9, 1),
        Pack::Glass => (Wave::Sine, 0.002, 1.4, 2),
        Pack::Arcade => (Wave::Square, 0.001, 0.15, 0),
        Pack::Marimba => (Wave::Triangle, 0.002, 0.35, 0),
        Pack::Clicks | Pack::Windows => (Wave::Triangle, 0.001, 0.05, 1),
    };
    let short = matches!(pack, Pack::Clicks | Pack::Windows);
    let end = notes.iter().map(|n| n.1 + if short { 0.04 } else { n.2 + release * 0.4 }).fold(0.0, f32::max) + 0.02;
    let len = (end * RATE as f32) as usize;
    let mut buf = vec![0f32; len];
    for &(semi, start, dur) in notes {
        let f = 440.0 * 2f32.powf((semi + 12 * octave) as f32 / 12.0);
        let dur = if short { 0.03 } else { dur };
        let s0 = (start * RATE as f32) as usize;
        let n = ((dur + release * 0.4) * RATE as f32) as usize;
        for i in 0..n.min(len.saturating_sub(s0)) {
            let t = i as f32 / RATE as f32;
            let env = if t < attack { t / attack } else if t < dur { 1.0 - 0.3 * (t - attack) / dur } else { 0.7 * (-(t - dur) / (release * 0.25)).exp() };
            let ph = (f * t).fract();
            let v = match wave {
                Wave::Sine => (std::f32::consts::TAU * ph).sin() + 0.25 * (std::f32::consts::TAU * 2.0 * ph).sin(),
                Wave::Triangle => 4.0 * (ph - 0.5).abs() - 1.0,
                Wave::Square => if ph < 0.5 { 0.5 } else { -0.5 },
            };
            buf[s0 + i] += v * env;
        }
    }
    let gain = 0.28 * volume.clamp(0.0, 1.0);
    let mut wav = Vec::with_capacity(44 + len * 2);
    let data_len = (len * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for v in buf {
        wav.extend_from_slice(&(((v * gain).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    wav
}

fn windows_alias(e: Event) -> &'static str {
    match e {
        Event::Permission | Event::Question | Event::Nudge | Event::Stuck => "SystemExclamation",
        Event::Error | Event::Limit => "SystemHand",
        Event::Finished | Event::PlanDone => "SystemAsterisk",
        _ => "SystemNotification",
    }
}

/// Plays `e` now, without waiting. Each sound cuts off the one before.
pub fn play(pack: Pack, e: Event, volume: f32) {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    if volume <= 0.0 {
        return;
    }
    if pack == Pack::Windows {
        let name = crate::win::wide(windows_alias(e));
        unsafe {
            let _ = PlaySoundW(PCWSTR(name.as_ptr()), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
        }
        return;
    }
    // PlaySoundW reads the buffer while it plays, so buffers live for the
    // whole run (a few KB each; volumes are rounded so there are few).
    static CACHE: OnceLock<Mutex<HashMap<(Pack, Event, u8), &'static [u8]>>> = OnceLock::new();
    let step = (volume.clamp(0.0, 1.0) * 10.0).round() as u8;
    let wav: &'static [u8] = *CACHE.get_or_init(Default::default).lock().unwrap().entry((pack, e, step)).or_insert_with(|| Box::leak(synth(pack, tune(e), step as f32 / 10.0).into_boxed_slice()));
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// What a session looked like at the last tick.
#[derive(Clone, Default)]
struct Seen {
    status: Status,
    done: usize,
    steps: usize,
    errors: usize,
    agents_live: usize,
    agents_done: usize,
    stuck: bool,
}

fn seen(s: &Session) -> Seen {
    Seen {
        status: s.status,
        done: s.live.done_count(),
        steps: s.live.steps.len(),
        errors: s.live.log.iter().filter(|a| a.is_error).count(),
        agents_live: s.live.agents.iter().filter(|a| a.is_live).count(),
        agents_done: s.live.agents.iter().filter(|a| !a.is_live && !a.is_failed).count(),
        stuck: s.stuck(crate::data::model::now_ms()),
    }
}

/// Turns snapshots into sound events, one per change.
#[derive(Default)]
pub struct Tracker {
    sessions: HashMap<String, Seen>,
    limit_band: HashMap<&'static str, u8>,
    started: bool,
}

impl Tracker {
    /// The events since the last call, each session's own (id, event).
    pub fn update(&mut self, sessions: &[Session], limits: &[(&'static str, f32)]) -> Vec<(Option<String>, Event)> {
        let mut out = Vec::new();
        let mut next = HashMap::new();
        for s in sessions {
            let now = seen(s);
            match self.sessions.get(&s.id) {
                None if self.started => out.push((Some(s.id.clone()), Event::SessionStart)),
                None => {}
                Some(was) => {
                    let id = Some(s.id.clone());
                    if now.status != was.status {
                        match now.status {
                            Status::Permission => out.push((id.clone(), Event::Permission)),
                            Status::Waiting => out.push((id.clone(), Event::Question)),
                            Status::Finished | Status::Idle if was.status == Status::Working => out.push((id.clone(), Event::Finished)),
                            Status::Error => out.push((id.clone(), Event::Error)),
                            _ => {}
                        }
                    }
                    if now.done > was.done && now.steps == was.steps {
                        out.push((id.clone(), if now.done == now.steps { Event::PlanDone } else { Event::StepDone }));
                    }
                    if now.errors > was.errors && now.status != Status::Error {
                        out.push((id.clone(), Event::Error));
                    }
                    if now.agents_live > was.agents_live {
                        out.push((id.clone(), Event::AgentStart));
                    }
                    if now.agents_done > was.agents_done {
                        out.push((id.clone(), Event::AgentDone));
                    }
                    if now.stuck && !was.stuck {
                        out.push((id, Event::Stuck));
                    }
                }
            }
            next.insert(s.id.clone(), now);
        }
        for (label, pct) in limits {
            let band = if *pct >= 95.0 { 2 } else if *pct >= 80.0 { 1 } else { 0 };
            let was = self.limit_band.insert(label, band).unwrap_or(band);
            if band > was {
                out.push((None, Event::Limit));
            }
        }
        self.sessions = next;
        self.started = true;
        out
    }
}

/// Whether the hour (0..24) is inside quiet hours `from..to` (wrapping midnight).
pub fn in_quiet_hours(hour: u8, from: u8, to: u8) -> bool {
    if from == to {
        false
    } else if from < to {
        (from..to).contains(&hour)
    } else {
        hour >= from || hour < to
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::{Live, Step};

    #[test]
    fn wav_header_and_length() {
        let w = synth(Pack::Chimes, tune(Event::Finished), 0.5);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        let data_len = u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize;
        assert_eq!(w.len(), 44 + data_len);
        assert!(data_len > RATE as usize / 2, "about a second long");
        assert!(w[44..].iter().any(|b| *b != 0), "not silent");
    }

    /// Plays one sound through Windows (audible): `cargo test -- --ignored plays`.
    #[test]
    #[ignore]
    fn plays() {
        use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
        for p in [Pack::Chimes, Pack::Arcade] {
            let w = synth(p, tune(Event::StepDone), 0.15);
            assert!(unsafe { PlaySoundW(windows::core::PCWSTR(w.as_ptr() as *const u16), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT) }.as_bool());
        }
    }

    fn session(status: Status, done: usize) -> Session {
        let steps = (0..3).map(|i| Step { text: format!("s{i}"), status: if i < done { "completed".into() } else { "pending".into() }, ..Default::default() }).collect();
        Session { id: "a".into(), status, live: Live { steps, ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn tracker_reports_each_change_once() {
        let mut t = Tracker::default();
        assert!(t.update(&[session(Status::Working, 0)], &[]).is_empty(), "first look is silent");
        let e: Vec<Event> = t.update(&[session(Status::Working, 1)], &[]).into_iter().map(|x| x.1).collect();
        assert_eq!(e, vec![Event::StepDone]);
        let e: Vec<Event> = t.update(&[session(Status::Permission, 1)], &[]).into_iter().map(|x| x.1).collect();
        assert_eq!(e, vec![Event::Permission]);
        assert!(t.update(&[session(Status::Permission, 1)], &[]).is_empty());
        let e: Vec<Event> = t.update(&[session(Status::Working, 3)], &[("5h", 81.0)]).into_iter().map(|x| x.1).collect();
        assert_eq!(e, vec![Event::PlanDone]);
        let e: Vec<Event> = t.update(&[session(Status::Idle, 3)], &[("5h", 96.0)]).into_iter().map(|x| x.1).collect();
        assert_eq!(e, vec![Event::Finished, Event::Limit]);
        let mut s = session(Status::Working, 3);
        s.last_ms = crate::data::model::now_ms() - 300_000;
        let e: Vec<Event> = t.update(&[s], &[]).into_iter().map(|x| x.1).collect();
        assert_eq!(e, vec![Event::Stuck], "five quiet minutes while working");
        assert!(in_quiet_hours(23, 22, 7) && in_quiet_hours(3, 22, 7) && !in_quiet_hours(12, 22, 7) && !in_quiet_hours(5, 5, 5));
    }
}
