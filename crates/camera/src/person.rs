//! Background blur, or a picture behind the person, on any PC: a small
//! model finds the person and the processor does the rest. For a PC
//! without NVIDIA's own effects (`nvidia.rs`), which are used where they
//! are there.
//!
//! The model is MediaPipe's selfie segmentation, the landscape one, by
//! Google (Apache-2.0), turned from its own format into ONNX with its
//! numbers unchanged (`assets/person.onnx`). It sees the picture at 256
//! by 144 and says for each dot how surely it is part of a person. That
//! rough outline is then fitted to the edges that are really in the
//! picture (a guided filter), and the background is blurred by itself, so
//! the person's own colors don't bleed out around them.

use std::sync::Arc;
use std::time::{Duration, Instant};
use tract_onnx::prelude::*;

/// What the model sees.
const SEES: (usize, usize) = (256, 144);
/// The outline and the blur are worked out at a quarter of the picture's
/// size each way.
const QUARTER: usize = 4;
/// In how many parts at once the full-size picture is put together.
const PARTS: usize = 4;

/// Something with a number for every dot, a row after another.
#[derive(Clone, Default)]
struct Sheet {
    wide: usize,
    high: usize,
    dots: Vec<f32>,
}

impl Sheet {
    fn new(wide: usize, high: usize) -> Sheet {
        Sheet { wide, high, dots: vec![0.0; wide * high] }
    }

    fn row(&self, row: usize) -> &[f32] {
        &self.dots[row * self.wide..][..self.wide]
    }
}

/// Between which two of `from` dots (or rows) each of `to` lies, and how far along.
fn places(from: usize, to: usize) -> Vec<(usize, usize, f32)> {
    (0..to)
        .map(|at| {
            let place = ((at as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, (from - 1) as f32);
            let first = place as usize;
            (first, (first + 1).min(from - 1), place - first as f32)
        })
        .collect()
}

/// `from` drawn at the size of `to`, by straight lines between its dots.
fn drawn(from: &Sheet, to: &mut Sheet) {
    let (across, down) = (places(from.wide, to.wide), places(from.high, to.high));
    let mut between = vec![0.0f32; from.wide];
    for (row, out) in to.dots.chunks_exact_mut(to.wide).enumerate() {
        blended(from, down[row], &mut between);
        spread(&between, &across, out);
    }
}

/// One row between two of a sheet's.
fn blended(from: &Sheet, (first, second, part): (usize, usize, f32), into: &mut [f32]) {
    for ((into, one), other) in into.iter_mut().zip(from.row(first)).zip(from.row(second)) {
        *into = one + (other - one) * part;
    }
}

/// A row made wider.
fn spread(from: &[f32], across: &[(usize, usize, f32)], into: &mut [f32]) {
    for (into, (first, second, part)) in into.iter_mut().zip(across) {
        *into = from[*first] + (from[*second] - from[*first]) * part;
    }
}

/// A row made `QUARTER` times as wide: two of the small dots lie on
/// either side of every four of the wide ones, always as far along.
/// `into` may end before the last small dot's own four do.
fn quadrupled(from: &[f32], into: &mut [f32]) {
    const ALONG: [f32; QUARTER] = [0.125, 0.375, 0.625, 0.875];
    let (Some(first), Some(last), wide) = (from.first(), from.last(), into.len()) else { return };
    into[..2.min(wide)].fill(*first);
    let from_there = &mut into[2.min(wide)..];
    let whole = (from.len() - 1).min(from_there.len() / QUARTER);
    for ((four, one), other) in from_there.as_chunks_mut::<QUARTER>().0.iter_mut().zip(from).zip(&from[1..]) {
        let step = other - one;
        *four = [one + step * ALONG[0], one + step * ALONG[1], one + step * ALONG[2], one + step * ALONG[3]];
    }
    from_there[whole * QUARTER..].fill(*last);
}

/// The nearest whole number of a value from 0 to 255. Added to this
/// number, a value's whole part is what its last byte holds, which the
/// processor does many at once, unlike the usual way.
fn rounded(value: f32) -> u8 {
    (value + 12_582_912.0).to_bits() as u8
}

/// Each dot becomes the middle of those within `reach` of it, across and
/// down. The edges count their last dot again and again.
fn smoothed(sheet: &mut Sheet, reach: usize, spare: &mut Vec<f32>) {
    let (wide, high) = (sheet.wide, sheet.high);
    if reach == 0 || wide == 0 || high == 0 {
        return;
    }
    let share = 1.0 / (2 * reach + 1) as f32;
    spare.clear();
    spare.resize(wide * high, 0.0);
    // Across: each row with its first dot again and again before it, and its last one after.
    let mut line = vec![0.0f32; wide + 2 * reach + 1];
    for (row, out) in sheet.dots.chunks_exact(wide).zip(spare.chunks_exact_mut(wide)) {
        line[..reach].fill(row[0]);
        line[reach..reach + wide].copy_from_slice(row);
        line[reach + wide..].fill(row[wide - 1]);
        let mut sum = line[..2 * reach + 1].iter().sum::<f32>();
        for ((out, next), last) in out.iter_mut().zip(&line[2 * reach + 1..]).zip(&line) {
            *out = sum * share;
            sum += next - last;
        }
    }
    // Down: a whole row of sums at a time, which the processor does many dots at once.
    let line = |row: usize| row.min(high - 1) * wide..(row.min(high - 1) + 1) * wide;
    let mut sums: Vec<f32> = spare[line(0)].iter().map(|value| value * (reach + 1) as f32).collect();
    for row in 1..=reach {
        sums.iter_mut().zip(&spare[line(row)]).for_each(|(sum, value)| *sum += value);
    }
    for row in 0..high {
        sheet.dots[line(row)].iter_mut().zip(&sums).for_each(|(out, sum)| *out = sum * share);
        let (next, last) = (&spare[line(row + reach + 1)], &spare[line(row.saturating_sub(reach))]);
        sums.iter_mut().zip(next).zip(last).for_each(|((sum, next), last)| *sum += next - last);
    }
}

/// The middle of every `QUARTER` by `QUARTER` block of a plane of bytes,
/// 0 to 1. `step` is how many bytes apart its dots are, `from` where the first is.
fn shrunk(plane: &[u8], (wide, high): (usize, usize), (step, from): (usize, usize), into: &mut Sheet) {
    let share = 1.0 / (255 * QUARTER * QUARTER) as f32;
    let mut sums = vec![0u32; into.wide];
    for (row, out) in into.dots.chunks_exact_mut(into.wide).enumerate() {
        sums.fill(0);
        for inner in 0..QUARTER {
            let line = &plane[(row * QUARTER + inner).min(high - 1) * wide * step..][..wide * step];
            if step == 1 && wide == into.wide * QUARTER {
                for (sum, block) in sums.iter_mut().zip(line.as_chunks::<QUARTER>().0) {
                    *sum += block.iter().map(|value| u32::from(*value)).sum::<u32>();
                }
            } else {
                for (at, sum) in sums.iter_mut().enumerate() {
                    *sum += (0..QUARTER).map(|dot| u32::from(line[(at * QUARTER + dot).min(wide - 1) * step + from])).sum::<u32>();
                }
            }
        }
        out.iter_mut().zip(&sums).for_each(|(out, sum)| *out = *sum as f32 * share);
    }
}

type Model = Arc<TypedRunnableModel>;

/// The outline of the person, worked out for a picture and kept until the next.
struct Outline {
    /// How surely each dot the model sees is part of a person, steadied over time.
    rough: Sheet,
    /// At a quarter of the picture's size: by what the picture's own
    /// brightness is multiplied, and what is added, to give the outline.
    times: Sheet,
    plus: Sheet,
    /// The outline itself at that size.
    small: Sheet,
}

/// Finds the person in pictures of one size, and changes what is behind them.
pub struct Finder {
    model: Model,
    size: (u32, u32),
    /// The picture at a quarter of its size: brightness, and its two colors (at half of that again).
    bright: Sheet,
    colors: [Sheet; 2],
    outline: Outline,
    seen: Vec<f32>,
    /// When the model was last asked, if it was.
    asked: Option<Instant>,
    spare: Vec<f32>,
}

/// How soon the model is asked again.
const ASK_AGAIN: Duration = Duration::from_millis(24);

/// How sure the outline has to be before a dot begins to count as the
/// person, and from where on it does wholly.
const PERSON_FROM: f32 = 0.35;
const PERSON_WHOLLY: f32 = 0.75;

fn sure(value: f32) -> f32 {
    let part = ((value - PERSON_FROM) / (PERSON_WHOLLY - PERSON_FROM)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

impl Finder {
    /// Readies the model. Takes about a tenth of a second.
    pub fn new(wide: u32, high: u32) -> Result<Finder, String> {
        if wide < 32 || high < 32 || !wide.is_multiple_of(2) || !high.is_multiple_of(2) {
            return Err("The camera's picture is too small for this.".to_string());
        }
        let model = || -> TractResult<Model> {
            tract_onnx::onnx()
                .model_for_read(&mut std::io::Cursor::new(include_bytes!("../assets/person.onnx")))?
                .with_input_fact(0, f32::fact([1, 3, SEES.1, SEES.0]).into())?
                .into_optimized()?
                .into_runnable()
        };
        let model = model().map_err(|err| format!("The background effect couldn't start: {err}."))?;
        let (quarter_wide, quarter_high) = ((wide as usize).div_ceil(QUARTER), (high as usize).div_ceil(QUARTER));
        let quarter = || Sheet::new(quarter_wide, quarter_high);
        let color = || Sheet::new((wide as usize / 2).div_ceil(QUARTER), (high as usize / 2).div_ceil(QUARTER));
        Ok(Finder {
            model,
            size: (wide, high),
            bright: quarter(),
            colors: [color(), color()],
            outline: Outline { rough: Sheet::new(SEES.0, SEES.1), times: quarter(), plus: quarter(), small: quarter() },
            seen: Vec::new(),
            asked: None,
            spare: Vec::new(),
        })
    }

    /// The picture size this was set up for.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Blurs everything in an NV12 picture but the person. `strength` runs from 0 to 1.
    pub fn run_nv12(&mut self, nv12: &mut [u8], wide: u32, high: u32, strength: f32) -> Result<(), String> {
        self.look(nv12, wide, high)?;
        // How far a dot is spread, going by the picture's own size.
        let reach = ((0.6 + 13.4 * strength.clamp(0.0, 1.0)) * self.bright.wide as f32 / 480.0).round().max(1.0) as usize;
        let [mut blue, mut red] = self.colors.clone();
        let mut bright = self.bright.clone();
        let mut outline = self.outline.small.clone();
        // A little around the person is kept out too: their edge isn't background.
        smoothed(&mut outline, 1, &mut self.spare);
        let mut counts = outline;
        counts.dots.iter_mut().for_each(|value| *value = (1.0 - *value * 1.6).max(0.0) + 0.0005);
        let mut color_counts = Sheet::new(blue.wide, blue.high);
        drawn(&counts, &mut color_counts);
        self.apart(&mut bright, counts, reach);
        self.apart(&mut blue, color_counts.clone(), reach.div_ceil(2));
        self.apart(&mut red, color_counts, reach.div_ceil(2));
        self.put(nv12, &Behind::Blurred { bright: &bright, colors: [&blue, &red] });
        Ok(())
    }

    /// Puts a picture behind the person in place of what is there. Both
    /// are NV12 of the size this was set up for.
    pub fn run_picture_nv12(&mut self, nv12: &mut [u8], wide: u32, high: u32, background: &[u8]) -> Result<(), String> {
        if background.len() < (wide * high * 3 / 2) as usize {
            return Err("The picture changed size.".to_string());
        }
        self.look(nv12, wide, high)?;
        self.put(nv12, &Behind::Picture(background));
        Ok(())
    }

    /// Blurs a sheet where `counts` says it is background, and only from there.
    fn apart(&mut self, sheet: &mut Sheet, mut counts: Sheet, reach: usize) {
        sheet.dots.iter_mut().zip(&counts.dots).for_each(|(value, count)| *value *= count);
        // Three times over comes close to how a lens blurs.
        for _ in 0..3 {
            smoothed(sheet, reach, &mut self.spare);
            smoothed(&mut counts, reach, &mut self.spare);
        }
        sheet.dots.iter_mut().zip(&counts.dots).for_each(|(value, count)| *value /= count);
    }

    /// Finds the person in a picture.
    fn look(&mut self, nv12: &[u8], wide: u32, high: u32) -> Result<(), String> {
        let (across, down) = (wide as usize, high as usize);
        if (wide, high) != self.size || nv12.len() < across * down * 3 / 2 {
            return Err("The picture changed size.".to_string());
        }
        let (bright, color) = nv12.split_at(across * down);
        shrunk(bright, (across, down), (1, 0), &mut self.bright);
        for (place, sheet) in self.colors.iter_mut().enumerate() {
            shrunk(color, (across / 2, down / 2), (2, place), sheet);
        }
        // At 60 pictures a second the model is asked for every other one;
        // the outline is fitted to each picture all the same.
        if self.asked.is_none_or(|asked| asked.elapsed() > ASK_AGAIN) {
            let now = Instant::now();
            self.find()?;
            self.asked = Some(now);
        }
        self.fit();
        Ok(())
    }

    /// Asks the model.
    fn find(&mut self) -> Result<(), String> {
        let dots = SEES.0 * SEES.1;
        let mut planes = [Sheet::new(SEES.0, SEES.1), Sheet::new(SEES.0, SEES.1), Sheet::new(SEES.0, SEES.1)];
        for (from, to) in [&self.bright, &self.colors[0], &self.colors[1]].into_iter().zip(&mut planes) {
            drawn(from, to);
        }
        // Red, green and blue from 0 to 1, a plane each.
        self.seen.resize(dots * 3, 0.0);
        let (red, rest) = self.seen.split_at_mut(dots);
        let (green, blue) = rest.split_at_mut(dots);
        for at in 0..dots {
            let (y, u, v) = ((planes[0].dots[at] - 16.0 / 255.0) * 1.164, planes[1].dots[at] - 0.5, planes[2].dots[at] - 0.5);
            red[at] = (y + 1.596 * v).clamp(0.0, 1.0);
            green[at] = (y - 0.392 * u - 0.813 * v).clamp(0.0, 1.0);
            blue[at] = (y + 2.017 * u).clamp(0.0, 1.0);
        }
        let failed = |err: TractError| format!("The background effect stopped working: {err}.");
        let input = Tensor::from_shape(&[1, 3, SEES.1, SEES.0], &self.seen).map_err(failed)?;
        let found = self.model.run(tvec!(input.into())).map_err(failed)?;
        let new = found[0].to_plain_array_view::<f32>().map_err(failed)?;
        let first = self.asked.is_none();
        for (old, new) in self.outline.rough.dots.iter_mut().zip(new.iter()) {
            // Small changes come in slowly, so the edge doesn't shimmer; big ones at once.
            let by = if first { 1.0 } else { (0.4 + (new - *old).abs() * 1.5).min(1.0) };
            *old += (new - *old) * by;
        }
        Ok(())
    }

    /// Fits the rough outline to the edges in the picture: near each dot,
    /// the line that best turns brightness into outline (a guided filter,
    /// from He, Sun and Tang's paper).
    fn fit(&mut self) {
        let outline = &mut self.outline;
        let reach = (self.bright.wide / 96).max(2);
        /// How much of a difference in brightness counts as an edge.
        const EDGE: f32 = 0.0008;
        drawn(&outline.rough, &mut outline.small);
        let (mut brightness, mut persons) = (self.bright.clone(), outline.small.clone());
        let (mut squares, mut together) = (self.bright.clone(), outline.small.clone());
        squares.dots.iter_mut().for_each(|value| *value *= *value);
        together.dots.iter_mut().zip(&self.bright.dots).for_each(|(value, bright)| *value *= bright);
        for sheet in [&mut brightness, &mut persons, &mut squares, &mut together] {
            smoothed(sheet, reach, &mut self.spare);
        }
        let found = brightness.dots.iter().zip(&persons.dots).zip(squares.dots.iter().zip(&together.dots));
        for (((bright, person), (square, both)), (times, plus)) in found.zip(outline.times.dots.iter_mut().zip(&mut outline.plus.dots)) {
            *times = (both - bright * person) / (square - bright * bright + EDGE);
            *plus = person - *times * bright;
        }
        smoothed(&mut outline.times, reach, &mut self.spare);
        smoothed(&mut outline.plus, reach, &mut self.spare);
        for (((small, times), plus), bright) in outline.small.dots.iter_mut().zip(&outline.times.dots).zip(&outline.plus.dots).zip(&self.bright.dots) {
            *small = sure(times * bright + plus);
        }
    }

    /// Mixes the person with what goes behind them, at the picture's full
    /// size, in a few parts at once.
    fn put(&self, nv12: &mut [u8], behind: &Behind) {
        let (wide, high) = (self.size.0 as usize, self.size.1 as usize);
        let (bright, color) = nv12[..wide * high * 3 / 2].split_at_mut(wide * high);
        let rows = (high / 2).div_ceil(PARTS) * 2;
        std::thread::scope(|scope| {
            for (part, (bright, color)) in bright.chunks_mut(rows * wide).zip(color.chunks_mut(rows / 2 * wide)).enumerate() {
                let mut work = move || self.put_rows(part * rows, bright, color, behind);
                if part + 1 == PARTS {
                    work();
                } else {
                    scope.spawn(work);
                }
            }
        });
    }

    /// One part of the picture, from row `from` on.
    fn put_rows(&self, from: usize, bright: &mut [u8], color: &mut [u8], behind: &Behind) {
        let (wide, high) = (self.size.0 as usize, self.size.1 as usize);
        let down = |sheet: &Sheet, row: usize| {
            let place = ((row as f32 + 0.5) / QUARTER as f32 - 0.5).clamp(0.0, (sheet.high - 1) as f32);
            (place as usize, (place as usize + 1).min(sheet.high - 1), place.fract())
        };
        let (mut between, mut small) = (vec![0.0f32; self.bright.wide], vec![0.0f32; self.colors[0].wide]);
        let full = || vec![0.0f32; wide];
        let (mut times, mut plus, mut back, mut shares) = (full(), full(), full(), full());
        for (number, line) in bright.chunks_exact_mut(wide).enumerate() {
            let row = from + number;
            let place = down(&self.bright, row);
            blended(&self.outline.times, place, &mut between);
            quadrupled(&between, &mut times);
            blended(&self.outline.plus, place, &mut between);
            quadrupled(&between, &mut plus);
            for (((share, value), times), plus) in shares.iter_mut().zip(line.iter()).zip(&times).zip(&plus) {
                *share = sure(f32::from(*value) * (1.0 / 255.0) * times + plus);
            }
            match behind {
                Behind::Blurred { bright, .. } => {
                    blended(bright, place, &mut between);
                    between.iter_mut().for_each(|value| *value *= 255.0);
                    quadrupled(&between, &mut back);
                }
                Behind::Picture(picture) => back.iter_mut().zip(&picture[row * wide..][..wide]).for_each(|(back, value)| *back = f32::from(*value)),
            }
            for ((value, back), share) in line.iter_mut().zip(&back).zip(&shares) {
                *value = rounded(back + (f32::from(*value) - back) * share);
            }
            if row % 2 == 1 {
                continue;
            }
            // The colors, kept once for every two-by-two square, go by the square's first dot.
            let line = &mut color[number / 2 * wide..][..wide];
            for part in 0..2 {
                let back = &mut back[..wide / 2];
                match behind {
                    Behind::Blurred { colors, .. } => {
                        blended(colors[part], down(colors[part], row / 2), &mut small);
                        small.iter_mut().for_each(|value| *value *= 255.0);
                        quadrupled(&small, back);
                    }
                    Behind::Picture(picture) => {
                        let theirs = &picture[wide * high + row / 2 * wide..][..wide];
                        back.iter_mut().zip(theirs.as_chunks::<2>().0).for_each(|(back, pair)| *back = f32::from(pair[part]));
                    }
                }
                for ((pair, back), share) in line.as_chunks_mut::<2>().0.iter_mut().zip(back.iter()).zip(shares.as_chunks::<2>().0) {
                    pair[part] = rounded(back + (f32::from(pair[part]) - back) * share[0]);
                }
            }
        }
    }
}

/// What goes behind the person.
enum Behind<'a> {
    Blurred { bright: &'a Sheet, colors: [&'a Sheet; 2] },
    /// NV12, of the picture's own size.
    Picture(&'a [u8]),
}
