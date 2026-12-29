//! Film mode, for making pictures and short films of the window without
//! anyone at the PC: development builds only. `BREAKERBOX_FILM` names a
//! script; the window plays it with made-up data and a pointer of its
//! own, and every frame is saved (`film\0001-00033.png`: its number and
//! its time in thousandths of a second) in the folder of the pictures.
//!
//! A script is one step a line, in points from the window's corner:
//! `move x y seconds`, `click`, `menu` (a right-click), `press`, `release`, `wait seconds`,
//! `wheel y`, `type words`, `take` (from here on frames are saved).
//!
//! `BREAKERBOX_FILM_FILE` is what "open a file" gives back, and
//! `BREAKERBOX_FILM_CAMERA` a folder with the camera's made-up picture
//! (`plain.rgba` and `blurred.rgba`, 1280 by 720).

use breakerbox_core::{Cooling, Follows, Reading, Request};
use eframe::egui::{self, Color32, Pos2, pos2, vec2};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

const PER_SECOND: f32 = 30.0;

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Move(Pos2, f32),
    Press,
    Release,
    /// The right button down, or up again.
    Right(bool),
    Wait(f32),
    Wheel(f32),
    Type(String),
    Take,
}

fn steps(script: &str) -> Vec<Step> {
    let mut found = Vec::new();
    for line in script.lines() {
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let numbers: Vec<f32> = words.filter_map(|word| word.parse().ok()).collect();
        let number = |at: usize| numbers.get(at).copied().unwrap_or(0.0);
        match first {
            "move" => found.push(Step::Move(pos2(number(0), number(1)), number(2).max(0.01))),
            "click" => found.extend([Step::Press, Step::Wait(0.09), Step::Release]),
            "menu" => found.extend([Step::Right(true), Step::Wait(0.09), Step::Right(false)]),
            "press" => found.push(Step::Press),
            "release" => found.push(Step::Release),
            "wait" => found.push(Step::Wait(number(0))),
            "wheel" => found.push(Step::Wheel(number(0))),
            "type" => found.extend(line.trim_start().trim_start_matches("type ").chars().flat_map(|letter| [Step::Type(letter.to_string()), Step::Wait(0.07)])),
            "take" => found.push(Step::Take),
            _ => {}
        }
    }
    found
}

pub(super) struct Film {
    steps: Vec<Step>,
    at: usize,
    started: Instant,
    lived: Option<Instant>,
    noted: u64,
    began: Instant,
    from: Pos2,
    pointer: Pos2,
    pressed: Option<Instant>,
    taking: Option<Instant>,
    asked: u32,
    saved: u32,
    folder: PathBuf,
    writers: Vec<std::sync::mpsc::Sender<(PathBuf, std::sync::Arc<egui::ColorImage>)>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Film {
    pub(super) fn from_env(pictures: &std::path::Path) -> Option<Film> {
        let script = std::fs::read_to_string(std::env::var_os("BREAKERBOX_FILM")?).ok()?;
        let folder = pictures.join("film");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).ok()?;
        let (mut writers, mut threads) = (Vec::new(), Vec::new());
        for _ in 0..4 {
            let (give, take) = std::sync::mpsc::channel::<(PathBuf, std::sync::Arc<egui::ColorImage>)>();
            writers.push(give);
            threads.push(std::thread::spawn(move || {
                for (file, picture) in take {
                    let _ = super::save_png(&file, &picture);
                }
            }));
        }
        let middle = pos2(600.0, 500.0);
        Some(Film { steps: steps(&script), at: 0, started: Instant::now(), lived: None, noted: 0, began: Instant::now(), from: middle, pointer: middle, pressed: None, taking: None, asked: 0, saved: 0, folder, writers, threads })
    }

    /// The pointer's part, before each frame: the real one is left out.
    pub(super) fn input(&mut self, input: &mut egui::RawInput) {
        input.events.retain(|event| !matches!(event, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } | egui::Event::PointerGone | egui::Event::MouseWheel { .. } | egui::Event::MouseMoved(_)));
        input.focused = true;
        let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        while let Some(step) = self.steps.get(self.at).cloned() {
            let gone = self.began.elapsed().as_secs_f32();
            match step.clone() {
                Step::Move(to, seconds) => {
                    let part = (gone / seconds).min(1.0);
                    // Starts and ends gently, as a hand does.
                    let eased = part * part * (3.0 - 2.0 * part);
                    self.pointer = self.from + (to - self.from) * eased;
                    if part < 1.0 {
                        break;
                    }
                    self.from = to;
                }
                Step::Wait(seconds) if gone < seconds => break,
                Step::Wait(_) => {}
                Step::Press => {
                    self.pressed = Some(Instant::now());
                    input.events.extend([egui::Event::PointerMoved(self.pointer), button(self.pointer, true)]);
                }
                Step::Right(down) => {
                    self.pressed = self.pressed.filter(|_| !down).or(down.then(Instant::now));
                    input.events.extend([egui::Event::PointerMoved(self.pointer), egui::Event::PointerButton { pos: self.pointer, button: egui::PointerButton::Secondary, pressed: down, modifiers: Default::default() }]);
                }
                Step::Release => input.events.extend([egui::Event::PointerMoved(self.pointer), button(self.pointer, false)]),
                Step::Wheel(by) => input.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, by), modifiers: Default::default() }),
                Step::Type(letter) => input.events.push(egui::Event::Text(letter)),
                Step::Take => self.taking = Some(Instant::now()),
            }
            self.at += 1;
            self.began = Instant::now();
            // One press or release a frame, as they would come by hand.
            if matches!(step, Step::Press | Step::Release | Step::Right(_)) {
                break;
            }
        }
        input.events.push(egui::Event::PointerMoved(self.pointer));
    }

    /// The pointer drawn, frames asked for and saved. True once it is over.
    pub(super) fn frame(&mut self, ctx: &egui::Context) -> bool {
        ctx.request_repaint();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::new("film pointer")));
        if let Some(since) = self.pressed.map(|at| at.elapsed().as_secs_f32()).filter(|since| *since < 0.45) {
            let part = since / 0.45;
            painter.circle_stroke(self.pointer, 6.0 + 16.0 * part, egui::Stroke::new(2.0_f32, Color32::from_white_alpha((150.0 * (1.0 - part)) as u8)));
        }
        let arrow = |grown: f32| [(0.0, 0.0), (0.0, 17.0), (4.6, 13.2), (7.8, 20.0), (10.6, 18.7), (7.5, 12.1), (13.2, 11.6)].map(|(x, y)| self.pointer + vec2(x, y) * grown).to_vec();
        let shape = arrow(1.05);
        for three in [[0usize, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]] {
            painter.add(egui::Shape::convex_polygon(three.map(|corner| shape[corner]).to_vec(), Color32::WHITE, egui::Stroke::NONE));
        }
        painter.add(egui::Shape::closed_line(shape, egui::Stroke::new(1.3_f32, Color32::from_black_alpha(220))));
        let pictures: Vec<_> = ctx.input(|input| input.events.iter().filter_map(|event| if let egui::Event::Screenshot { image, user_data, .. } = event { Some((image.clone(), user_data.data.as_ref().and_then(|data| data.downcast_ref::<u32>().copied()).unwrap_or(0))) } else { None }).collect());
        for (image, at) in pictures {
            self.saved += 1;
            let _ = self.writers[self.saved as usize % 4].send((self.folder.join(format!("{:04}-{at:05}.png", self.saved)), image));
        }
        let over = self.at >= self.steps.len();
        if let Some(taking) = self.taking.filter(|_| !over) {
            let gone = taking.elapsed().as_secs_f32();
            if gone * PER_SECOND >= self.asked as f32 {
                self.asked = (gone * PER_SECOND) as u32 + 1;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new((gone * 1000.0) as u32)));
            }
        }
        if over && self.began.elapsed().as_secs_f32() > 0.5 {
            self.writers.clear();
            for thread in self.threads.drain(..) {
                let _ = thread.join();
            }
            return true;
        }
        false
    }

    /// Temperatures that move, and fans that go by them, once a tenth of a second.
    pub(super) fn live(&mut self, readings: &mut Vec<Reading>, cooling: &mut Cooling, past: &mut BTreeMap<String, VecDeque<f32>>) {
        let time = self.started.elapsed().as_secs_f32();
        let gpu = |time: f32| 58.0 - 9.0 * (time * 0.45).cos() + 1.5 * (time * 1.7).sin();
        let cpu = |time: f32| 55.0 + 5.0 * (time * 0.6).sin() + 2.0 * (time * 2.3).sin();
        let coolant = |time: f32| 31.2 + 0.5 * (time * 0.2).sin();
        let first = self.lived.is_none();
        if self.lived.is_some_and(|at| at.elapsed().as_secs_f32() < 0.1) {
            return;
        }
        self.lived = Some(Instant::now());
        let at = |id: &str, label: &str, celsius: f32| Reading { id: id.into(), label: label.into(), celsius };
        *readings = vec![at("gpu0", "NVIDIA GeForce RTX 4080", gpu(time)), at("cpu", "AMD Ryzen 7 7800X3D", cpu(time))];
        cooling.coolant = Some(coolant(time));
        let (gpu_now, cpu_now, coolant_now) = (gpu(time), cpu(time), coolant(time));
        for (place, fan) in cooling.fans.iter_mut().filter(|fan| !fan.pump).enumerate() {
            let wanted = fan.rules.iter().map(|rule| {
                let heat = match rule.follows {
                    Follows::Gpu => gpu_now,
                    Follows::Cpu => cpu_now,
                    _ => coolant_now,
                };
                let points = &rule.points;
                let after = points.iter().position(|(celsius, _)| *celsius >= heat);
                match (after, points.last()) {
                    (Some(0), _) => f32::from(points[0].1),
                    (Some(after), _) => {
                        let ((from, low), (to, high)) = (points[after - 1], points[after]);
                        f32::from(low) + (f32::from(high) - f32::from(low)) * (heat - from) / (to - from).max(0.1)
                    }
                    (None, Some((_, most))) => f32::from(*most),
                    (None, None) => 40.0,
                }
            }).fold(0.0, f32::max);
            let now = f32::from(fan.rpm.unwrap_or(800));
            let goes = 260.0 + wanted * 15.0 + place as f32 * 4.0;
            fan.rpm = Some((if first { goes } else { now + (goes - now) * 0.15 }) as u16);
            fan.percent = Some(wanted as u8);
        }
        if !first && time as u64 != self.noted {
            self.noted = time as u64;
            super::note_speeds(past, &cooling.fans);
            super::remember(past, readings);
        }
        // The last minute, as if the window had been open all along.
        if first {
            for ago in (0..60).rev() {
                let then = time - ago as f32;
                super::remember(past, &[at("gpu0", "", gpu(then)), at("cpu", "", cpu(then))]);
                let mut fans = cooling.fans.clone();
                for (place, fan) in fans.iter_mut().enumerate() {
                    fan.rpm = fan.rpm.map(|rpm| (f32::from(rpm) + 34.0 * (then * (0.09 + 0.017 * place as f32) + 1.7 * place as f32).sin() + 14.0 * (then * (0.31 + 0.05 * place as f32)).sin()) as u16);
                }
                super::note_speeds(past, &fans);
            }
        }
    }

    /// What the engine would do, for the made-up fans.
    pub(super) fn answers(cooling: &mut Cooling, request: Request) {
        match request {
            Request::CoolingLights { lighting } => cooling.lighting = lighting,
            Request::CoolingShow { serial } => cooling.showing = serial,
            Request::CoolingPreset { preset } => {
                for fan in cooling.fans.iter_mut().filter(|fan| fan.preset == Some(preset.id)) {
                    fan.rules = preset.rules.clone();
                }
                match cooling.presets.iter_mut().find(|has| has.id == preset.id) {
                    Some(has) => *has = preset,
                    None => cooling.presets.push(preset),
                }
            }
            Request::CoolingAssign { serial, preset } => {
                if let Some(fan) = cooling.fans.iter_mut().find(|fan| fan.serial == serial) {
                    fan.rules = preset.and_then(|id| cooling.presets.iter().find(|has| has.id == id)).map(|has| has.rules.clone()).unwrap_or_default();
                    fan.preset = preset;
                }
            }
            _ => {}
        }
    }

    /// A case with fans all round, for the pictures.
    pub(super) fn cooling(mut cooling: Cooling) -> Cooling {
        let like = cooling.fans[2].clone();
        let named = [("FAN-A", "Front top", 860), ("FAN-B", "Front middle", 855), ("FAN-C", "Front bottom", 870), ("FAN-D", "Top left", 742), ("FAN-E", "Top right", 748), ("FAN-F", "Rear", 910), ("FAN-G", "Bottom left", 690), ("FAN-H", "Bottom right", 694)];
        cooling.fans.truncate(1);
        for (place, (serial, name, rpm)) in named.into_iter().enumerate() {
            let id = if place < 3 { 3 } else { 1 };
            let rules = cooling.presets.iter().find(|has| has.id == id).map(|has| has.rules.clone()).unwrap_or_default();
            cooling.fans.push(breakerbox_core::FanInfo { channel: place as u8 + 2, serial: serial.into(), name: Some(name.into()), rpm: Some(rpm), preset: Some(id), rules, ..like.clone() });
        }
        cooling.lighting.brightness = 100;
        (cooling.lighting.card, cooling.lighting.memory, cooling.lighting.strips) = (true, true, true);
        // A keyboard and a mat too, all of them in Breakerbox's hands.
        (cooling.lighting.keyboard, cooling.lighting.mat) = (true, true);
        let kept = || Some(breakerbox_core::StripLights { state: breakerbox_core::MemoryState::InCharge });
        (cooling.strips, cooling.keyboard, cooling.mat) = (kept(), kept(), kept());
        if let Some(memory) = &mut cooling.memory {
            memory.state = breakerbox_core::MemoryState::InCharge;
        }
        // Lighting set up beforehand: `BREAKERBOX_FILM_LIGHTS` names its file.
        if let Some(lighting) = std::env::var_os("BREAKERBOX_FILM_LIGHTS").and_then(|file| std::fs::read_to_string(file).ok()) {
            match serde_json::from_str(&lighting) {
                Ok(lighting) => cooling.lighting = lighting,
                Err(why) => eprintln!("The film's lighting can't be read: {why}"),
            }
        }
        cooling
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_read_a_step_a_line() {
        let read = steps("take\nmove 10 20 0.5\nclick\nwait 1\ntype hi\n# a note\nwheel -40");
        assert_eq!(read[..5], [Step::Take, Step::Move(pos2(10.0, 20.0), 0.5), Step::Press, Step::Wait(0.09), Step::Release]);
        assert_eq!((read.len(), read[6].clone(), read[read.len() - 1].clone()), (11, Step::Type("h".into()), Step::Wheel(-40.0)));
    }
}
