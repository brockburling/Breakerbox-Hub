//! Pretend devices: each answers as its family's papers say a real one
//! does, and remembers what it was told. For tests, and for seeing the
//! pages with gear nobody here owns (development builds).

use crate::lamps::Reports;
use crate::{Kind, Wire};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

enum Model {
    /// Only remembers.
    Plain,
    LampArray { kind: u32, asked: u16 },
    Via { version: u16 },
    /// A keyboard on one of RongYuan's boards, showing a wave.
    RongYuan,
    Logitech { zones: u8 },
    /// Lit by zone the newer way, and key by key too or not.
    LogitechKeys { keys: bool },
}

struct State {
    model: Model,
    features: Vec<Vec<u8>>,
    written: Vec<Vec<u8>>,
    answers: VecDeque<Vec<u8>>,
    shown: Vec<[u8; 3]>,
    /// Shown once the look is whole.
    coming: Vec<[u8; 3]>,
    own_look: bool,
    /// Said whenever there is nothing else to say.
    always: Option<Vec<u8>>,
    /// What it gives when a feature report is asked for.
    gives: Option<Vec<u8>>,
    /// A VIA keyboard's brightness, effect, hue and strength.
    via: [u8; 4],
    stored: bool,
}

/// What a pretend device looks like from the outside.
#[derive(Clone)]
pub struct Bench(Arc<Mutex<State>>);

struct Cable(Bench);

/// The numbers the standard's own example gives its reports.
pub const LAMP_REPORTS: Reports = Reports { attributes: 1, request: 2, response: 3, update: 4, control: 6 };

fn made(model: Model, lights: usize) -> (Box<dyn Wire>, Bench) {
    let bench = Bench(Arc::new(Mutex::new(State { model, features: Vec::new(), written: Vec::new(), answers: VecDeque::new(), shown: vec![[0; 3]; lights], coming: vec![[0; 3]; lights], own_look: true, always: None, gives: None, via: [120, 7, 30, 200], stored: false })));
    (Box::new(Cable(bench.clone())), bench)
}

/// One that only remembers what it was sent.
pub fn bench() -> (Box<dyn Wire>, Bench) {
    made(Model::Plain, 0)
}

/// One that gives these answers in turn, whatever it is asked.
pub fn answering(answers: &[&[u8]]) -> (Box<dyn Wire>, Bench) {
    let (wire, bench) = bench();
    bench.held().answers.extend(answers.iter().map(|answer| answer.to_vec()));
    (wire, bench)
}

/// One that says the same thing whenever it is listened to.
pub fn repeating(report: &[u8]) -> (Box<dyn Wire>, Bench) {
    let (wire, bench) = bench();
    bench.held().always = Some(report.to_vec());
    (wire, bench)
}

/// Another way into the same device.
pub fn another(bench: &Bench) -> Box<dyn Wire> {
    Box::new(Cable(bench.clone()))
}

/// A device that follows Windows' standard, with its lights in two rows.
pub fn lamp_array(kind: u32, lights: usize) -> (Box<dyn Wire>, Bench) {
    made(Model::LampArray { kind, asked: 0 }, lights)
}

pub fn via_keyboard(version: u16) -> (Box<dyn Wire>, Bench) {
    made(Model::Via { version }, 0)
}

pub fn rongyuan_keyboard() -> (Box<dyn Wire>, Bench) {
    made(Model::RongYuan, 0)
}

pub fn logitech(zones: u8) -> (Box<dyn Wire>, Bench) {
    made(Model::Logitech { zones }, zones.into())
}

pub fn logitech_keyboard(keys: bool) -> (Box<dyn Wire>, Bench) {
    made(Model::LogitechKeys { keys }, 0)
}

impl Bench {
    fn held(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    /// What it gives from now on when a feature report is asked for.
    pub fn gives(&self, report: &[u8]) {
        self.held().gives = Some(report.to_vec());
    }
    /// Another program shows a color of its own.
    pub fn paint(&self, color: [u8; 3]) {
        self.held().shown.fill(color);
    }
    pub fn features(&self) -> Vec<Vec<u8>> {
        self.held().features.clone()
    }
    pub fn written(&self) -> Vec<Vec<u8>> {
        self.held().written.clone()
    }
    pub fn shown(&self) -> Vec<[u8; 3]> {
        self.held().shown.clone()
    }
    pub fn own_look(&self) -> bool {
        self.held().own_look
    }
    pub fn via(&self) -> [u8; 4] {
        self.held().via
    }
    pub fn stored(&self) -> bool {
        self.held().stored
    }
}

impl Wire for Cable {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        let mut state = self.0.held();
        state.written.push(report.to_vec());
        let mut answer = report.to_vec();
        match state.model {
            Model::Via { version } => {
                match report[1] {
                    1 => answer[2..4].copy_from_slice(&version.to_be_bytes()),
                    // It has lights per key, and none under it.
                    7 | 8 if report[2] != 3 => answer[1] = 0xFF,
                    7 => match report[3] {
                        1 => state.via[0] = report[4],
                        2 => state.via[1] = report[4],
                        4 => (state.via[2], state.via[3]) = (report[4], report[5]),
                        _ => {}
                    },
                    8 => match report[3] {
                        1 => answer[4] = state.via[0],
                        2 => answer[4] = state.via[1],
                        4 => (answer[4], answer[5]) = (state.via[2], state.via[3]),
                        _ => {}
                    },
                    9 => state.stored = true,
                    _ => answer[1] = 0xFF,
                }
                state.answers.push_back(answer);
            }
            Model::Logitech { zones } => {
                // Its lights are the feature at place 5.
                let mut said = report.to_vec();
                said[4..].fill(0);
                match (report[2], report[3] >> 4) {
                    (0, 0) if report[4..6] == [0x80, 0x70] && zones > 0 => said[4] = 5,
                    (5, 0) => said[4] = zones,
                    // Three looks a zone; the steady color is the last of them.
                    (5, 1) => (said[4], said[7]) = (report[4], 3),
                    (5, 2) if report[5] == 2 => said[7] = 1,
                    (5, 14) => said[4..7].copy_from_slice(&state.shown[usize::from(report[4])]),
                    (5, 8) => state.own_look = report[4] == 0,
                    // As the G502 HERO does: a color is taken, and shown only once the PC has the lights.
                    (5, 3) if !state.own_look && report[5] == 2 => {
                        let zone = usize::from(report[4]);
                        state.shown[zone] = [report[6], report[7], report[8]];
                    }
                    _ => {}
                }
                state.answers.push_back(said);
            }
            Model::LogitechKeys { keys } => {
                let mut said = report.to_vec();
                said[4..].fill(0);
                match (report[2], report[3] >> 4, report[4], report[5]) {
                    (0, 0, 0x80, 0x81) if keys => said[4] = 6,
                    (0, 0, 0x80, 0x71) => said[4] = 7,
                    // The lights 1, 2 and 105, and 210 on the second page.
                    (6, 0, _, 0) => (said[6], said[6 + 13]) = (0b110, 0b10),
                    (6, 0, _, 1) => said[6 + 12] = 0b100,
                    // Two zones of three effects, the last of them steady.
                    (7, 0, 0xFF, _) => said[6] = 2,
                    (7, 0, _, 0xFF) => said[8] = 3,
                    (7, 0, _, 2) => said[7] = 1,
                    _ => {}
                }
                state.answers.push_back(said);
            }
            _ => {}
        }
        Ok(())
    }

    fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        let mut state = self.0.held();
        Ok(state.answers.pop_front().or_else(|| state.always.clone()))
    }

    fn set_feature(&mut self, report: &[u8]) -> Result<(), String> {
        let mut state = self.0.held();
        let state = &mut *state;
        state.features.push(report.to_vec());
        if let Model::LampArray { asked, .. } = &mut state.model {
            match report[0] {
                2 => *asked = u16::from_le_bytes([report[1], report[2]]),
                4 => {
                    for place in 0..usize::from(report[1]) {
                        let lamp = usize::from(u16::from_le_bytes([report[3 + place * 2], report[4 + place * 2]]));
                        let at = 19 + place * 4;
                        state.coming[lamp] = [report[at], report[at + 1], report[at + 2]];
                    }
                    if report[2] == 1 && !state.own_look {
                        state.shown = state.coming.clone();
                    }
                }
                6 => state.own_look = report[1] == 1,
                _ => return Err("no such report".into()),
            }
        }
        Ok(())
    }

    fn get_feature(&mut self, number: u8, size: usize) -> Result<Vec<u8>, String> {
        let state = self.0.held();
        if let (Model::Plain, Some(gives)) = (&state.model, &state.gives) {
            return Ok(gives.clone());
        }
        if let Model::RongYuan = state.model {
            let mut said = vec![0u8; size];
            said[1..9].copy_from_slice(&[0x87, 4, 3, 2, 8, 9, 8, 7]);
            return Ok(said);
        }
        let Model::LampArray { kind, asked } = state.model else { return Err("no such report".into()) };
        let count = state.shown.len();
        let mut said = vec![0u8; size];
        said[0] = number;
        let mut put = |at: usize, value: u32| said[at..at + 4].copy_from_slice(&value.to_le_bytes());
        match number {
            1 => {
                for (at, value) in [(3, 300_000), (7, 100_000), (11, 10_000), (15, kind), (19, 10_000)] {
                    put(at, value);
                }
                said[1..3].copy_from_slice(&(count as u16).to_le_bytes());
            }
            3 => {
                let row = (count / 2).max(1);
                let (column, down) = (usize::from(asked) % row, usize::from(asked) / row);
                put(3, (300_000 * column / (row - 1).max(1)) as u32);
                put(7, (95_000 * down) as u32);
                said[1..3].copy_from_slice(&asked.to_le_bytes());
            }
            _ => return Err("no such report".into()),
        }
        Ok(said)
    }
}

/// One of each family, for seeing the pages.
pub fn one_of_each() -> Vec<(String, Box<dyn crate::Lit>)> {
    let mut all: Vec<(String, Box<dyn crate::Lit>)> = Vec::new();
    if let Some(razer) = crate::razer::Razer::new(0x0257, bench().0) {
        all.push(("razer".into(), Box::new(razer)));
    }
    if let Some(razer) = crate::razer::Razer::new(0x0099, bench().0) {
        all.push(("razer mouse".into(), Box::new(razer)));
    }
    if let Ok(apex) = crate::makers::Made::new(0x1038, 0x1610, (65, 643), bench().0, None) {
        all.push(("steelseries".into(), Box::new(apex)));
    }
    if let Ok(lamps) = crate::lamps::Lamps::new("HyperX Alloy Origins".into(), LAMP_REPORTS, lamp_array(1, 100).0) {
        all.push(("lamps".into(), Box::new(lamps)));
    }
    if let Ok(via) = crate::via::Via::new("Keychron Q1".into(), via_keyboard(0x000C).0) {
        all.push(("via".into(), Box::new(via)));
    }
    if let Ok(board) = crate::rongyuan::Board::new("Akko 5075B Plus".into(), "", rongyuan_keyboard().0) {
        all.push(("rongyuan".into(), Box::new(board)));
    }
    debug_assert!(all.iter().any(|(_, lit)| lit.kind() == Kind::Keyboard));
    all
}
