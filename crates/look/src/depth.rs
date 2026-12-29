//! Depth: what makes tiles, buttons and lights look less flat. Tiles and
//! buttons are lit from above, only just (the user wants no bubbles: a
//! hint of light, never a gloss), soft lights fade out smoothly, and a faint
//! light sits behind the page. All of it is plain triangles with a color
//! at each corner, so it costs next to nothing to draw.

use crate::Look;
use egui::epaint::{CornerRadiusF32, Mesh, Vertex, WHITE_UV};
use egui::{Color32, Context, Id, Pos2, Rect, Shape, Vec2, pos2};

/// The fills that are drawn lit from above, each with its color at the
/// top and at the bottom, and what a slider's knob looks like.
#[derive(Clone, Debug, Default)]
pub(crate) struct Depth {
    fills: Vec<(Color32, Color32, Color32)>,
    pub knob: Color32,
    /// Outlines of tiles, and the lighter color they have at the top.
    pub edge: (Color32, Color32),
}

fn toward(a: Color32, b: Color32, t: f32) -> Color32 {
    let part = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(part(a.r(), b.r()), part(a.g(), b.g()), part(a.b(), b.b()))
}

impl Depth {
    pub fn of(l: &Look, buttons: &[Color32]) -> Depth {
        let (light, dark) = (Color32::WHITE, Color32::BLACK);
        let lit = |fill: Color32, up: f32, down: f32| (fill, toward(fill, light, up), toward(fill, dark, down));
        let mut fills = vec![if l.dark { lit(l.surface, 0.018, 0.05) } else { lit(l.surface, 0.0, 0.03) }, lit(l.accent, 0.04, 0.04)];
        fills.extend(buttons.iter().map(|fill| if l.dark { lit(*fill, 0.014, 0.035) } else { lit(*fill, 0.10, 0.01) }));
        Depth { fills, knob: if l.dark { l.text } else { Color32::WHITE }, edge: (l.raised, if l.dark { toward(l.raised, light, 0.05) } else { l.raised }) }
    }

    pub fn keep(self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(Id::new("depth"), self));
    }

    pub fn kept(ctx: &Context) -> Depth {
        ctx.data(|data| data.get_temp(Id::new("depth"))).unwrap_or_default()
    }

    /// The colors `fill` has at the top and at the bottom. A page fading in
    /// draws everything see-through: it is known all the same.
    pub fn lit(&self, fill: Color32) -> Option<(Color32, Color32)> {
        if fill.a() == 0 {
            return None;
        }
        let part = f32::from(fill.a()) / 255.0;
        let near = |a: Color32| {
            let a = a.gamma_multiply(part);
            [(a.r(), fill.r()), (a.g(), fill.g()), (a.b(), fill.b())].iter().all(|(x, y)| x.abs_diff(*y) <= u8::from(part < 1.0))
        };
        self.fills.iter().find(|(base, _, _)| near(*base)).map(|(_, top, bottom)| (top.gamma_multiply(part), bottom.gamma_multiply(part)))
    }
}

/// A box with round corners, its color by where in it one is: `color`
/// gets 0 to 1 across and 0 to 1 down. Its edge is as soft as one of the
/// screen's dots.
pub fn shaded(area: Rect, round: CornerRadiusF32, dots: f32, color: impl Fn(f32, f32) -> Color32) -> Mesh {
    let mut mesh = Mesh::default();
    if !area.is_positive() {
        return mesh;
    }
    let most = area.size().min_elem() / 2.0;
    // The right side from top to bottom, then the left from bottom to top.
    let corners = [(area.right_top(), Vec2::new(-1.0, 1.0), round.ne, 0.75f32), (area.right_bottom(), Vec2::new(-1.0, -1.0), round.se, 0.0), (area.left_bottom(), Vec2::new(1.0, -1.0), round.sw, 0.25), (area.left_top(), Vec2::new(1.0, 1.0), round.nw, 0.5)];
    let half = 0.5 / dots;
    // The same number of steps in every corner, so left and right stay opposite each other.
    let steps = ((corners.iter().map(|(_, _, size, _)| size.min(most)).fold(0.0f32, f32::max) * dots).ceil() as usize + 1).clamp(1, 24);
    let mut around: Vec<(Pos2, Vec2)> = Vec::new();
    for (at, inward, size, from) in corners {
        let size = size.min(most).max(half);
        for step in 0..=steps {
            let out = Vec2::angled((from + 0.25 * step as f32 / steps as f32) * std::f32::consts::TAU);
            around.push((at + inward * size + out * size, out));
        }
    }
    let count = around.len() as u32;
    let shade = |at: Pos2| color(((at.x - area.left()) / area.width()).clamp(0.0, 1.0), ((at.y - area.top()) / area.height()).clamp(0.0, 1.0));
    for (at, out) in &around {
        let inner = *at - *out * half;
        mesh.vertices.push(Vertex { pos: inner, uv: WHITE_UV, color: shade(inner) });
    }
    for (at, out) in &around {
        mesh.vertices.push(Vertex { pos: *at + *out * half, uv: WHITE_UV, color: Color32::TRANSPARENT });
    }
    // Inside: strips from side to side, so a color that changes on the way down stays level.
    for at in 0..count / 2 - 1 {
        let (right, below) = (at, at + 1);
        let (left, left_below) = (count - 1 - at, count - 2 - at);
        mesh.add_triangle(right, below, left);
        mesh.add_triangle(below, left_below, left);
    }
    for at in 0..count {
        let next = (at + 1) % count;
        mesh.add_triangle(at, next, count + at);
        mesh.add_triangle(next, count + next, count + at);
    }
    mesh
}

/// A soft round light: strongest in the middle, gone at `reach`, with no rings in it.
pub fn halo(middle: Pos2, reach: f32, color: Color32) -> Shape {
    soft_light(middle, Vec2::splat(reach), color)
}

/// The same, as wide and as high as asked.
pub fn soft_light(middle: Pos2, reach: Vec2, color: Color32) -> Shape {
    const RINGS: u32 = 14;
    const ROUND: u32 = 56;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: middle, uv: WHITE_UV, color });
    for ring in 1..=RINGS {
        let far = ring as f32 / RINGS as f32;
        // Falls off gently at both ends.
        let strength = (1.0 - far * far).powi(2);
        for step in 0..ROUND {
            let out = Vec2::angled(step as f32 / ROUND as f32 * std::f32::consts::TAU);
            mesh.vertices.push(Vertex { pos: middle + out * reach * far, uv: WHITE_UV, color: color.gamma_multiply(strength) });
        }
    }
    for step in 0..ROUND {
        let next = (step + 1) % ROUND;
        mesh.add_triangle(0, 1 + step, 1 + next);
        for ring in 0..RINGS - 1 {
            let (a, b) = (1 + ring * ROUND, 1 + (ring + 1) * ROUND);
            mesh.add_triangle(a + step, b + step, b + next);
            mesh.add_triangle(a + step, b + next, a + next);
        }
    }
    Shape::mesh(mesh)
}

/// A bar that grows brighter toward its end, as a level or a slider's filled part.
pub fn bright_bar(area: Rect, color: Color32, dots: f32) -> Shape {
    let round = CornerRadiusF32::same(area.height() / 2.0);
    Shape::mesh(shaded(area, round, dots, |across, _| color.gamma_multiply(0.55 + 0.45 * across)))
}

/// What is under a line of readings: the line's color, fading out toward
/// the bottom of `area`.
pub fn under_line(points: &[Pos2], area: Rect, color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    for point in points {
        mesh.vertices.push(Vertex { pos: *point, uv: WHITE_UV, color });
        mesh.vertices.push(Vertex { pos: pos2(point.x, area.bottom()), uv: WHITE_UV, color: Color32::TRANSPARENT });
    }
    for at in 0..(points.len() as u32).saturating_sub(1) * 2 {
        mesh.add_triangle(at, at + 1, at + 2);
    }
    Shape::mesh(mesh)
}

/// The light behind a page: the accent's from above, where `x` is (the
/// tab that is open), and a little of the second color from below.
pub fn ambient(whole: Rect, x: f32, l: &Look) -> [Shape; 2] {
    let (above, below) = if l.dark { (0.11, 0.028) } else { (0.10, 0.06) };
    [
        soft_light(pos2(x, whole.top() - 30.0), Vec2::new(whole.width() * 0.55, 380.0), l.accent.gamma_multiply(above)),
        soft_light(pos2(whole.right() - whole.width() * 0.12, whole.bottom() + 60.0), Vec2::new(whole.width() * 0.5, 330.0), l.second.gamma_multiply(below)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ThemeSettings, look};

    #[test]
    fn a_shaded_box_fills_its_place_and_no_more() {
        for dots in [1.0f32, 1.5] {
            let area = Rect::from_min_size(pos2(10.0, 20.0), Vec2::new(120.0, 60.0));
            let mesh = shaded(area, CornerRadiusF32::same(12.0), dots, |_, down| Color32::from_gray((down * 200.0) as u8 + 20));
            assert!(mesh.is_valid() && mesh.calc_bounds().expand(0.01).contains_rect(area));
            assert!(area.expand(0.51 / dots).contains_rect(mesh.calc_bounds()));
            // The solid part is as big as the box, less its corners and half a dot around.
            let solid = |three: &[u32]| three.iter().all(|at| mesh.vertices[*at as usize].color.a() == 255);
            let size: f32 = mesh.indices.chunks(3).filter(|three| solid(three)).map(|three| {
                let [a, b, c] = [0, 1, 2].map(|at| mesh.vertices[three[at] as usize].pos);
                ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
            }).sum();
            let wanted = area.area() - (4.0 - std::f32::consts::PI) * 144.0;
            assert!((size - wanted).abs() < 250.0, "{size} for {wanted}");
        }
        assert!(shaded(Rect::NOTHING, CornerRadiusF32::ZERO, 1.0, |_, _| Color32::WHITE).is_empty());
    }

    #[test]
    fn known_fills_are_lit_also_while_a_page_fades_in_and_others_are_left() {
        let l = look(&ThemeSettings::default());
        let depth = Depth::of(&l, &[l.raised]);
        let (top, bottom) = depth.lit(l.raised).unwrap();
        assert!(top.r() > l.raised.r() && bottom.r() < l.raised.r());
        assert!(depth.lit(l.raised.gamma_multiply(0.5)).is_some_and(|(top, _)| top.a() < 140));
        assert!(depth.lit(Color32::from_rgb(200, 10, 10)).is_none() && depth.lit(Color32::TRANSPARENT).is_none());
        assert!(depth.lit(l.background).is_none(), "what is set into a tile stays dark");
    }

    #[test]
    fn a_soft_light_is_gone_at_its_edge() {
        let Shape::Mesh(mesh) = halo(pos2(0.0, 0.0), 40.0, Color32::WHITE) else { panic!("triangles") };
        assert!(mesh.is_valid());
        assert!(mesh.vertices.iter().filter(|dot| dot.pos.to_vec2().length() > 39.9).all(|dot| dot.color.a() == 0));
    }
}
