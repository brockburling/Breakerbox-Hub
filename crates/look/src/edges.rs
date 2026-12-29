//! Thin outlines that look the same all the way round. The toolkit draws
//! a one-point line as wide as the interface size makes it (nine tenths
//! of a dot on the screen at 90 %), so each side of a box falls between
//! dots in its own way and the corners break into specks. Here every thin
//! outline is a whole number of dots wide, sits exactly on them, and is
//! as strong round the corners as along the sides. The same pass draws
//! tiles, buttons and knobs lit from above (see `depth`).

use crate::depth::{Depth, halo, shaded};
use egui::epaint::{CornerRadiusF32, Mesh, RectShape, Vertex, WHITE_UV};
use egui::{Color32, Context, LayerId, Pos2, Rect, Shape, StrokeKind, Vec2, pos2};

/// Outlines wider than this many dots are fine as the toolkit draws them.
const THIN: f32 = 4.5;

/// Has every outline in this window drawn this way, whoever adds it.
pub fn even(ctx: &Context) {
    ctx.on_end_pass("even outlines", std::sync::Arc::new(|ctx: &Context| {
        let dots = ctx.pixels_per_point();
        let depth = Depth::kept(ctx);
        let mut layers: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
        let behind = LayerId::background();
        if !layers.contains(&behind) {
            layers.push(behind);
        }
        ctx.graphics_mut(|graphics| {
            for layer in layers {
                let Some(list) = graphics.get_mut(layer) else { continue };
                for place in 0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(place), |clipped| evened(&mut clipped.shape, dots, &depth));
                }
            }
        });
    }));
}

/// One shape, with any thin outline in it drawn evenly. `dots`: how many
/// of the screen's dots a point is.
fn evened(shape: &mut Shape, dots: f32, depth: &Depth) {
    match shape {
        Shape::Vec(inside) => inside.iter_mut().for_each(|shape| evened(shape, dots, depth)),
        Shape::Rect(rect) => {
            let lit = lit_from_above(rect, dots, depth);
            let outline = split(rect, dots, depth);
            match (lit, outline) {
                (Some(fill), Some(Shape::Vec(mut both))) => {
                    both[0] = fill;
                    *shape = Shape::Vec(both);
                }
                (Some(fill), _) if rect.stroke.is_empty() => *shape = fill,
                (_, Some(both)) => *shape = both,
                _ => {}
            }
        }
        // A slider's knob, as the toolkit draws it: a button's fill with an outline in the text's color.
        Shape::Circle(knob) if (5.0..14.0).contains(&knob.radius) && knob.stroke.width > 0.0 && depth.lit(knob.fill).is_some() => {
            let part = f32::from(knob.fill.a()) / 255.0;
            let round = CornerRadiusF32::same(knob.radius);
            let face = depth.knob.gamma_multiply(part);
            *shape = Shape::Vec(vec![
                halo(knob.center + Vec2::new(0.0, 1.5), knob.radius * 1.45, Color32::from_black_alpha((70.0 * part) as u8)),
                Shape::mesh(shaded(Rect::from_center_size(knob.center, Vec2::splat(knob.radius * 1.8)), round, dots, |_, down| face.lerp_to_gamma(Color32::from_black_alpha(face.a()), 0.05 * down))),
            ]);
        }
        _ => {}
    }
}

/// A tile's or a button's fill, a little lighter at its top than at its
/// bottom. `None` for any other box, and for ones too small for it to show.
fn lit_from_above(rect: &RectShape, dots: f32, depth: &Depth) -> Option<Shape> {
    if rect.blur_width > 0.0 || rect.brush.is_some() || rect.rect.width() < 14.0 || rect.rect.height() < 14.0 || !rect.rect.is_finite() {
        return None;
    }
    let (top, bottom) = depth.lit(rect.fill)?;
    let on_dots = |at: Pos2| pos2((at.x * dots).round(), (at.y * dots).round()) / dots;
    let area = Rect::from_min_max(on_dots(rect.rect.min), on_dots(rect.rect.max));
    // Under an outline it stops half a dot short, so none of it shows past the edge.
    let area = if rect.stroke.is_empty() { area } else { area.shrink(0.5 / dots) };
    // Most of the change is near the top, as light falls on something.
    Some(Shape::mesh(shaded(area, CornerRadiusF32::from(rect.corner_radius), dots, move |_, down| top.lerp_to_gamma(bottom, down))))
}

/// A box with a thin outline as its fill and the outline on top.
fn split(rect: &RectShape, dots: f32, depth: &Depth) -> Option<Shape> {
    let stroke = rect.stroke;
    if stroke.width <= 0.0 || stroke.color == Color32::TRANSPARENT || rect.blur_width > 0.0 || rect.brush.is_some() || stroke.width * dots > THIN || !rect.rect.is_finite() {
        return None;
    }
    let grown = match rect.stroke_kind {
        StrokeKind::Inside => 0.0,
        StrokeKind::Middle => stroke.width / 2.0,
        StrokeKind::Outside => stroke.width,
    };
    let on_dots = |at: Pos2| pos2((at.x * dots).round(), (at.y * dots).round()) / dots;
    let outer = Rect::from_min_max(on_dots(rect.rect.min - Vec2::splat(grown)), on_dots(rect.rect.max + Vec2::splat(grown)));
    let wide = (stroke.width * dots).round().max(1.0);
    if outer.size().min_elem() * dots < wide * 2.0 + 2.0 {
        return None;
    }
    let mut round = CornerRadiusF32::from(rect.corner_radius);
    let most = outer.size().min_elem() / 2.0;
    for corner in [&mut round.nw, &mut round.ne, &mut round.sw, &mut round.se] {
        *corner = (*corner + if *corner > 0.0 { grown } else { 0.0 }).min(most);
    }
    let mut inside = rect.clone();
    inside.stroke = egui::Stroke::NONE;
    if rect.stroke_kind == StrokeKind::Inside {
        inside.rect = outer;
        inside.round_to_pixels = Some(false);
        // Under a solid outline the fill stops at its middle, so none of it shows past the edge.
        if stroke.color.is_opaque() {
            let half = wide / dots / 2.0;
            inside.rect = outer.shrink(half);
        }
    }
    Some(Shape::Vec(vec![Shape::Rect(inside), Shape::mesh(ring(outer, round, wide, stroke.color, if stroke.color == depth.edge.0 { depth.edge.1 } else { stroke.color }, dots))]))
}

/// The outline: four loops round the box, clear, solid, solid, clear.
/// Along a side the solid part covers its row of dots exactly and is
/// gone at the next one; round a corner it is as strong, and smooth.
/// `top` is its color at the upper edge, from where it changes to `color`.
fn ring(outer: Rect, round: CornerRadiusF32, wide: f32, color: Color32, top: Color32, dots: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let loops = [(-0.5, false), (0.15, true), (wide - 0.15, true), (wide + 0.5, false)];
    let shade = |y: f32| if top == color { color } else { top.lerp_to_gamma(color, ((y - outer.top()) / outer.height()).clamp(0.0, 1.0)) };
    // Each corner: where it is, which way its middle lies, its size, and the angle it starts at.
    let corners = [(outer.right_bottom(), Vec2::new(-1.0, -1.0), round.se, 0.0f32), (outer.left_bottom(), Vec2::new(1.0, -1.0), round.sw, 0.25), (outer.left_top(), Vec2::new(1.0, 1.0), round.nw, 0.5), (outer.right_top(), Vec2::new(-1.0, 1.0), round.ne, 0.75)];
    let mut each = 0;
    for (inset, solid) in loops {
        let inset = inset / dots;
        let before = mesh.vertices.len();
        for (at, inward, size, from) in corners {
            let steps = ((size * dots).ceil() as usize + 2).min(40);
            let reach = size.max(inset);
            let middle = at + inward * reach;
            for step in 0..=steps {
                let angle = (from + 0.25 * step as f32 / steps as f32) * std::f32::consts::TAU;
                let pos = middle + Vec2::angled(angle) * (reach - inset);
                mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color: if solid { shade(pos.y) } else { Color32::TRANSPARENT } });
            }
        }
        each = (mesh.vertices.len() - before) as u32;
    }
    for band in 0..loops.len() as u32 - 1 {
        for at in 0..each {
            let next = (at + 1) % each;
            let (a, b) = (band * each + at, band * each + next);
            mesh.add_triangle(a, b, a + each);
            mesh.add_triangle(b, b + each, a + each);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Stroke;

    /// How strongly the outline covers the middle of one of the screen's dots.
    fn covers(mesh: &Mesh, dots: f32, x: f32, y: f32) -> f32 {
        let at = pos2((x + 0.5) / dots, (y + 0.5) / dots);
        let mut most = 0.0f32;
        for three in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|corner| mesh.vertices[three[corner] as usize]);
            let cross = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
            let whole = cross(a.pos, b.pos, c.pos);
            if whole.abs() < 1e-9 {
                continue;
            }
            let (u, v, w) = (cross(b.pos, c.pos, at) / whole, cross(c.pos, a.pos, at) / whole, cross(a.pos, b.pos, at) / whole);
            if u >= -1e-4 && v >= -1e-4 && w >= -1e-4 {
                most = most.max((u * f32::from(a.color.a()) + v * f32::from(b.color.a()) + w * f32::from(c.color.a())) / 255.0);
            }
        }
        most
    }

    #[test]
    fn an_outline_is_the_same_on_every_side_at_any_interface_size() {
        for dots in [0.75f32, 0.9, 1.0, 1.1, 1.25, 1.5] {
            let shape = RectShape::new(Rect::from_min_size(pos2(10.3, 20.7), Vec2::new(120.4, 60.2)), 12.0, Color32::BLACK, Stroke::new(1.0_f32, Color32::WHITE), StrokeKind::Inside);
            let Some(Shape::Vec(both)) = split(&shape, dots, &Depth::default()) else { panic!("left as it was at {dots}") };
            let [_, Shape::Mesh(mesh)] = both.as_slice() else { panic!("no outline") };
            let edge = |points: f32| (points * dots).round();
            let (left, top, right, bottom) = (edge(10.3), edge(20.7), edge(130.7), edge(80.9));
            let wide = (1.0 * dots).round().max(1.0);
            let (x, y) = (((left + right) / 2.0).floor(), ((top + bottom) / 2.0).floor());
            for (what, on, off) in [("left", (left, y), (left - 1.0, y)), ("right", (right - 1.0, y), (right, y)), ("top", (x, top), (x, top - 1.0)), ("bottom", (x, bottom - 1.0), (x, bottom))] {
                assert!(covers(mesh, dots, on.0, on.1) > 0.99, "{what} at {dots}: {}", covers(mesh, dots, on.0, on.1));
                assert!(covers(mesh, dots, off.0, off.1) < 0.01, "{what} spills over at {dots}");
            }
            assert!(covers(mesh, dots, left + wide, y) < 0.01, "too wide at {dots}");
            // Round the corner no row of dots is without a strong one.
            for row in 0..(8.0 * dots) as i32 {
                let strongest = (0..20).map(|column| covers(mesh, dots, left + column as f32, top + row as f32)).fold(0.0f32, f32::max);
                assert!(strongest > 0.6, "the corner fades to {strongest} at {dots}, row {row}");
            }
        }
    }

    #[test]
    fn wide_outlines_soft_shadows_and_plain_boxes_are_left_as_they_are() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(50.0));
        let with = |stroke: Stroke| RectShape::new(area, 4.0, Color32::BLACK, stroke, StrokeKind::Inside);
        assert!(split(&with(Stroke::NONE), 1.0, &Depth::default()).is_none());
        assert!(split(&with(Stroke::new(6.0_f32, Color32::WHITE)), 1.0, &Depth::default()).is_none());
        assert!(split(&with(Stroke::new(1.0_f32, Color32::WHITE)).with_blur_width(8.0), 1.0, &Depth::default()).is_none());
        assert!(split(&with(Stroke::new(1.0_f32, Color32::WHITE)), 1.0, &Depth::default()).is_some());
    }
}
