//! Hand-drawn widgets: the raindrop slider, the title-bar buttons and the
//! keyboard focus ring.

use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

use super::theme;
use crate::levels::{limit_jump, slide};

/// Outline of an upside-down raindrop: a circle of `radius` around `center`
/// that narrows to a point `tip` below the center (round top, point down).
/// The points go around the shape once, convex, ending at the tip.
pub fn raindrop_points(center: Pos2, radius: f32, tip: f32) -> Vec<Pos2> {
    let tip = tip.max(radius * 1.05);
    // The sides leave the circle where they are tangent to it.
    let alpha = (radius / tip).acos();
    let down = std::f32::consts::FRAC_PI_2;
    let start = down + alpha;
    let end = down + std::f32::consts::TAU - alpha;
    const STEPS: usize = 28;
    let mut points: Vec<Pos2> = (0..=STEPS)
        .map(|i| {
            let a = start + (end - start) * i as f32 / STEPS as f32;
            pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    points.push(pos2(center.x, center.y + tip));
    points
}

/// Size of the raindrop handle.
const HANDLE_RADIUS: f32 = 8.5;
const HANDLE_TIP: f32 = 13.0;
const RAIL_HEIGHT: f32 = 4.0;

/// A 0..=100 slider with a raindrop handle. Click or drag to set; when it
/// has keyboard focus the arrow keys move it by 1, Page Up/Down by 10, and
/// Home/End towards the ends. Nothing moves it by more than
/// [`crate::levels::MAX_JUMP`] at once. `mark` draws a tick at that value (0 = none).
pub fn drop_slider(ui: &mut Ui, value: &mut f64, mark: f64) -> Response {
    let height = 2.0 * HANDLE_RADIUS + HANDLE_TIP - HANDLE_RADIUS + 8.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    let left = rect.left() + HANDLE_RADIUS + 2.0;
    let right = rect.right() - HANDLE_RADIUS - 2.0;
    let rail_y = rect.top() + 4.0 + HANDLE_RADIUS + (HANDLE_TIP - HANDLE_RADIUS) / 2.0;
    let old = *value;
    let slide_id = response.id.with("slide");

    // Distance of the handle from the pointer while pressed, see levels::slide.
    let held: Option<f64> = ui.data(|d| d.get_temp(slide_id));
    // egui reports neither a movement that arrives together with the release nor
    // a whole flick within one frame, so look at the events: where this press
    // began, if in this frame, and where it ended.
    let clicked = response.clicked();
    let (mut press, mut release) = (None, None);
    let (primary_down, origin) = ui.input(|i| {
        for e in &i.events {
            let egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } = e else { continue };
            if *pressed && held.is_none() && press.is_none() {
                press = Some(*pos);
            } else if !*pressed && release.is_none() && (held.is_some() || press.is_some() || clicked) {
                release = Some(*pos);
            }
        }
        (i.pointer.primary_down(), i.pointer.press_origin())
    });
    let on_slider =
        |p: Pos2| ui.is_enabled() && response.interact_rect.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id());
    let pointer_pos = match release {
        Some(p) => (held.is_some() || press.map_or(clicked, on_slider)).then_some(p),
        None if primary_down && response.is_pointer_button_down_on() => response.interact_pointer_pos(),
        None => None,
    };
    if let Some(pos) = pointer_pos {
        let at = |pos: Pos2| f64::from(((pos.x - left) / (right - left)).clamp(0.0, 1.0)) * 100.0;
        let pointer = at(pos);
        let offset = held.unwrap_or_else(|| {
            // The pointer may have moved on since the press in this very frame.
            let pressed = at(press.or(origin).unwrap_or(pos));
            slide(*value, None, pressed) - pressed
        });
        let level = slide(*value, Some(offset), pointer);
        ui.data_mut(|d| d.insert_temp(slide_id, level - pointer));
        *value = level.round();
    }
    if !response.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<f64>(slide_id));
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() },
            )
        });
        let step = ui.input(|i| {
            let mut step = 0.0;
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp) {
                step += 1.0;
            }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown) {
                step -= 1.0;
            }
            if i.key_pressed(egui::Key::PageUp) {
                step += 10.0;
            }
            if i.key_pressed(egui::Key::PageDown) {
                step -= 10.0;
            }
            if i.key_pressed(egui::Key::Home) {
                step = -1000.0;
            }
            if i.key_pressed(egui::Key::End) {
                step = 1000.0;
            }
            step
        });
        if step != 0.0 {
            *value = limit_jump(value.round(), value.round() + step);
        }
    }
    if *value != old {
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let colors = theme::colors(ui);
        let painter = ui.painter();
        let x = egui::lerp(left..=right, (*value / 100.0) as f32);
        let rail = Rect::from_min_max(pos2(left, rail_y - RAIL_HEIGHT / 2.0), pos2(right, rail_y + RAIL_HEIGHT / 2.0));
        painter.rect_filled(rail, RAIL_HEIGHT / 2.0, colors.rail);
        let filled = Rect::from_min_max(rail.min, pos2(x, rail.max.y));
        painter.rect_filled(filled, RAIL_HEIGHT / 2.0, colors.accent);
        if mark > 0.0 && mark < 100.0 {
            let mx = egui::lerp(left..=right, (mark / 100.0) as f32);
            painter.vline(mx, rail_y + 5.0..=rail_y + 10.0, Stroke::new(1.5, ui.visuals().weak_text_color()));
        }

        // The point of the drop sits on the rail, the round part above it.
        let center = pos2(x, rail_y - (HANDLE_TIP - HANDLE_RADIUS) / 2.0 - 1.0);
        let shadow: Vec<Pos2> =
            raindrop_points(center + vec2(0.0, 1.5), HANDLE_RADIUS + 0.5, HANDLE_TIP + 0.5);
        painter.add(Shape::convex_polygon(shadow, colors.handle_shadow, Stroke::NONE));
        let active = response.hovered() || response.dragged() || response.has_focus();
        let border = if active { colors.accent } else { colors.handle_border };
        painter.add(Shape::convex_polygon(
            raindrop_points(center, HANDLE_RADIUS, HANDLE_TIP),
            colors.handle,
            Stroke::new(if active { 1.5 } else { 1.0 }, border),
        ));
    }
    response
}

/// Icons of the title-bar buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitleIcon {
    Minimize,
    Maximize,
    Restore,
    Close,
    Refresh,
    Menu,
}

/// Lines of an icon in a unit box (-1..1), drawn as stroked segments.
pub fn icon_segments(icon: TitleIcon) -> Vec<[(f32, f32); 2]> {
    match icon {
        // A real X: two diagonals of the same length, crossing in the middle.
        TitleIcon::Close => vec![[(-1.0, -1.0), (1.0, 1.0)], [(-1.0, 1.0), (1.0, -1.0)]],
        // Chevrons as in GNOME: down = minimize, up = maximize.
        TitleIcon::Minimize => vec![[(-1.0, -0.5), (0.0, 0.5)], [(0.0, 0.5), (1.0, -0.5)]],
        TitleIcon::Maximize => vec![[(-1.0, 0.5), (0.0, -0.5)], [(0.0, -0.5), (1.0, 0.5)]],
        // Two overlapping windows, as on Windows: a whole square in front,
        // the visible edges of one behind it (no diagonals: it must not look
        // like the close X next to it).
        TitleIcon::Restore => vec![
            [(-1.0, -0.4), (0.4, -0.4)],
            [(0.4, -0.4), (0.4, 1.0)],
            [(0.4, 1.0), (-1.0, 1.0)],
            [(-1.0, 1.0), (-1.0, -0.4)],
            [(-0.4, -0.4), (-0.4, -1.0)],
            [(-0.4, -1.0), (1.0, -1.0)],
            [(1.0, -1.0), (1.0, 0.4)],
            [(1.0, 0.4), (0.4, 0.4)],
        ],
        TitleIcon::Menu => vec![[(-1.0, -0.7), (1.0, -0.7)], [(-1.0, 0.0), (1.0, 0.0)], [(-1.0, 0.7), (1.0, 0.7)]],
        TitleIcon::Refresh => Vec::new(), // drawn as an arc, see paint_icon
    }
}

pub fn paint_icon(ui: &Ui, icon: TitleIcon, center: Pos2, half: f32, color: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.6, color);
    if icon == TitleIcon::Refresh {
        // A circular arrow: an arc of ~300 degrees and an arrow head.
        let r = half;
        let start = -std::f32::consts::FRAC_PI_2 + 0.5;
        let end = start + 5.0;
        let pts: Vec<Pos2> = (0..=24)
            .map(|i| {
                let a = start + (end - start) * i as f32 / 24.0;
                pos2(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect();
        let tip = pts[pts.len() - 1];
        painter.add(Shape::line(pts, stroke));
        let a = end;
        // Tangent direction at the end of the arc.
        let dir = vec2(-a.sin(), a.cos());
        let normal = vec2(a.cos(), a.sin());
        let head = 0.55 * r;
        painter.line_segment([tip, tip - dir * head + normal * head * 0.6], stroke);
        painter.line_segment([tip, tip - dir * head - normal * head * 0.6], stroke);
        return;
    }
    for [(x1, y1), (x2, y2)] in icon_segments(icon) {
        painter.line_segment([center + vec2(x1, y1) * half, center + vec2(x2, y2) * half], stroke);
    }
}

/// A round title-bar button (as in GNOME's header bars) with a drawn icon.
pub fn title_button(ui: &mut Ui, icon: TitleIcon, tooltip: &str) -> Response {
    let size = 26.0;
    let (rect, response) = ui.allocate_exact_size(vec2(size + 4.0, size), Sense::click());
    if ui.is_rect_visible(rect) {
        let colors = theme::colors(ui);
        let circle = rect.center();
        let window_control = matches!(icon, TitleIcon::Minimize | TitleIcon::Maximize | TitleIcon::Restore | TitleIcon::Close);
        let fill = if response.is_pointer_button_down_on() {
            colors.button_pressed
        } else if response.hovered() {
            colors.button_hover
        } else if window_control {
            colors.button
        } else {
            Color32::TRANSPARENT
        };
        if window_control {
            ui.painter().circle_filled(circle, 12.0, fill);
        } else {
            ui.painter().rect_filled(Rect::from_center_size(circle, vec2(size + 4.0, size)), 6.0, fill);
        }
        let half = match icon {
            TitleIcon::Close => 3.6,
            TitleIcon::Minimize | TitleIcon::Maximize => 4.2,
            TitleIcon::Restore => 4.2,
            TitleIcon::Menu => 6.0,
            TitleIcon::Refresh => 6.0,
        };
        paint_icon(ui, icon, circle, half, ui.visuals().strong_text_color());
    }
    response.on_hover_text(tooltip)
}

/// A checkbox whose box has a clearly visible border also while unchecked
/// (egui's own has none, and its gray fill nearly disappears on light panels).
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: &str) -> Response {
    let colors = theme::colors(ui);
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.bg_stroke = Stroke::new(1.5, colors.checkbox_border);
        widgets.hovered.bg_stroke = Stroke::new(1.5, colors.accent);
        widgets.active.bg_stroke = Stroke::new(1.5, colors.accent);
        ui.checkbox(checked, text)
    })
    .inner
}

/// Where the window title goes in the title bar: centered on the whole bar
/// when it fits between the left and the right button groups, otherwise
/// centered in the free space between them. Returns the horizontal range
/// of the text and whether it must be shortened to fit (None: no room at all).
pub fn title_span(bar_left: f32, bar_right: f32, left_end: f32, right_start: f32, text_width: f32) -> Option<(f32, f32, bool)> {
    const GAP: f32 = 8.0;
    let (free_left, free_right) = (left_end + GAP, right_start - GAP);
    let free = free_right - free_left;
    if free < 16.0 {
        return None;
    }
    let center = (bar_left + bar_right) / 2.0;
    let half = text_width / 2.0;
    if center - half >= free_left && center + half <= free_right {
        return Some((center - half, center + half, false));
    }
    if text_width <= free {
        let mid = (free_left + free_right) / 2.0;
        return Some((mid - half, mid + half, false));
    }
    Some((free_left, free_right, true))
}

/// Remembers whether focus is being moved with the keyboard, so the focus
/// ring is drawn for Tab navigation but not after a mouse click.
pub fn track_keyboard_focus(ctx: &egui::Context) {
    let id = Id::unique("luminance-keyboard-focus");
    let (tab, pointer) = ctx.input(|i| (i.key_pressed(egui::Key::Tab), i.pointer.any_pressed()));
    if tab {
        ctx.data_mut(|d| d.insert_temp(id, true));
    } else if pointer {
        ctx.data_mut(|d| d.insert_temp(id, false));
    }
}

/// Draws a clearly visible ring (2.5 px accent color plus a thin contrasting
/// outline) around the widget that has keyboard focus.
pub fn paint_focus_ring(ctx: &egui::Context) {
    let keyboard = ctx.data(|d| d.get_temp::<bool>(Id::unique("luminance-keyboard-focus")).unwrap_or(false));
    if !keyboard {
        return;
    }
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let Some(response) = ctx.read_response(id) else { return };
    let accent = ctx.global_style().visuals.selection.bg_fill;
    let outline = ctx.global_style().visuals.panel_fill;
    let painter = ctx.layer_painter(response.layer_id);
    let rect = response.rect.expand(3.0);
    painter.rect_stroke(rect, 6.0, Stroke::new(FOCUS_RING_WIDTH + 2.0, outline), egui::StrokeKind::Outside);
    painter.rect_stroke(rect, 6.0, Stroke::new(FOCUS_RING_WIDTH, accent), egui::StrokeKind::Outside);
}

/// Width of the keyboard focus ring (egui's own is 1 px).
pub const FOCUS_RING_WIDTH: f32 = 2.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raindrop_is_round_on_top_and_pointed_below() {
        let c = pos2(50.0, 20.0);
        let pts = raindrop_points(c, 8.0, 13.0);
        let top = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let bottom = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        // Round top: the highest point is the top of the circle.
        assert!((top - (c.y - 8.0)).abs() < 0.05, "top {top}");
        // Point down: the lowest point is the tip, straight below the center.
        let tip = *pts.last().unwrap();
        assert_eq!(bottom, tip.y);
        assert!((tip.y - (c.y + 13.0)).abs() < 1e-4 && (tip.x - c.x).abs() < 1e-4);
        // Symmetric left/right.
        let min_x = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let max_x = pts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        assert!(((c.x - min_x) - (max_x - c.x)).abs() < 0.05);
        // Convex: every turn has the same sign.
        let n = pts.len();
        let sign = |i: usize| {
            let (a, b, cc) = (pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
            ((b - a).x * (cc - b).y - (b - a).y * (cc - b).x).signum()
        };
        let s0 = sign(0);
        assert!((0..n).all(|i| sign(i) == s0 || sign(i) == 0.0), "not convex");
        // Only the tip is outside the circle.
        for p in &pts[..n - 1] {
            assert!(((*p - c).length() - 8.0).abs() < 1e-3);
        }
    }

    #[test]
    fn restore_icon_does_not_look_like_close() {
        let restore = icon_segments(TitleIcon::Restore);
        // Only horizontal and vertical lines: no diagonal like the X.
        for [(x1, y1), (x2, y2)] in &restore {
            assert!(x1 == x2 || y1 == y2, "diagonal {:?}", ((x1, y1), (x2, y2)));
        }
        assert_ne!(restore, icon_segments(TitleIcon::Close));
        // Two squares: the front one closed, at the lower left.
        let front = [(-1.0, -0.4), (0.4, -0.4), (0.4, 1.0), (-1.0, 1.0)];
        for i in 0..4 {
            assert!(restore.contains(&[front[i], front[(i + 1) % 4]]));
        }
        // Inside the unit box, as the other icons.
        assert!(restore.iter().flatten().all(|(x, y)| x.abs() <= 1.0 && y.abs() <= 1.0));
    }

    #[test]
    fn title_never_overlaps_the_buttons() {
        // Bar of the window from its minimum width (340) up: icon and refresh
        // end at 70, the menu and window buttons take the last 150 px.
        let text = 70.0;
        let mut w = 340.0;
        while w <= 1000.0 {
            let (left_end, right_start) = (70.0, w - 150.0);
            let (a, b, short) = title_span(0.0, w, left_end, right_start, text).expect("room for the title");
            assert!(a >= left_end && b <= right_start, "width {w}: {a}..{b}");
            assert!(!short, "width {w}: the whole title fits");
            if w >= 2.0 * 150.0 + text + 16.0 {
                assert!(((a + b) / 2.0 - w / 2.0).abs() < 1e-3, "width {w}: not centered");
            }
            w += 1.0;
        }
        // At the minimum width the old centered title (135..205) ran under the
        // menu button (from 190); now it moves left.
        let (a, b, short) = title_span(0.0, 340.0, 70.0, 190.0, text).unwrap();
        assert!(b <= 190.0 && a >= 70.0 && !short);
        // Too narrow for the whole text: shortened to the free space.
        let (a, b, short) = title_span(0.0, 300.0, 70.0, 150.0, text).unwrap();
        assert!(short && a >= 70.0 && b <= 150.0);
        assert_eq!(title_span(0.0, 200.0, 70.0, 80.0, text), None);
    }

    #[test]
    fn title_placement_at_the_limits() {
        // Exactly touching the free space on the left: still centered.
        assert_eq!(title_span(0.0, 200.0, 72.0, 200.0, 40.0), Some((80.0, 120.0, false)));
        // Exactly as wide as the free space (8..88): whole, not shortened.
        assert_eq!(title_span(0.0, 400.0, 0.0, 96.0, 80.0), Some((8.0, 88.0, false)));
        // The smallest free space that still gets a (shortened) title: 16 px.
        assert_eq!(title_span(0.0, 400.0, 0.0, 32.0, 70.0), Some((8.0, 24.0, true)));
        assert_eq!(title_span(0.0, 400.0, 0.0, 31.0, 70.0), None);
    }

    #[test]
    fn close_icon_is_a_symmetric_x() {
        let segs = icon_segments(TitleIcon::Close);
        assert_eq!(segs.len(), 2);
        for [(x1, y1), (x2, y2)] in &segs {
            // Diagonals of the same length through the center.
            assert_eq!((x1 + x2, y1 + y2), (0.0, 0.0));
            assert_eq!(x1.abs(), y1.abs());
        }
        assert_ne!(segs[0], segs[1]);
    }
}

#[cfg(test)]
mod slider_tests {
    use super::*;
    use eframe::egui::{Context, Event, Modifiers, PointerButton, RawInput};

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Frames {
        /// Every event in its own.
        Separate,
        /// The press together with the movement.
        PressWithMove,
        /// The last movement together with the release.
        MoveWithRelease,
        /// Everything at once, as a quick flick or a slow frame delivers it.
        One,
    }

    /// Presses at the first position (in points of the slider) and moves the
    /// pointer along the others; returns the level.
    fn gesture(mut value: f64, pointer: &[f64], frames: Frames) -> f64 {
        let ctx = Context::default();
        let mut rect = Rect::NOTHING;
        let mut frame = |events: Vec<Event>| {
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(460.0, 300.0)));
            let mut output = ctx.run_ui(RawInput { screen_rect, events, ..Default::default() }, |ui| {
                rect = drop_slider(ui, &mut value, 25.0).rect;
            });
            output.textures_delta.clear();
            rect
        };
        frame(vec![]);
        let rect = frame(vec![]);
        let (left, right) = (rect.left() + HANDLE_RADIUS + 2.0, rect.right() - HANDLE_RADIUS - 2.0);
        let at = |p: f64| pos2(egui::lerp(left..=right, p as f32 / 100.0), rect.center().y);
        let button = |p: f64, pressed| {
            let (pos, modifiers) = (at(p), Modifiers::NONE);
            Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
        };
        frame(vec![Event::PointerMoved(at(pointer[0]))]);
        let mut events = vec![button(pointer[0], true)];
        for &p in &pointer[1..] {
            if matches!(frames, Frames::Separate | Frames::MoveWithRelease) {
                frame(std::mem::take(&mut events));
            }
            events.push(Event::PointerMoved(at(p)));
        }
        if matches!(frames, Frames::Separate | Frames::PressWithMove) {
            frame(std::mem::take(&mut events));
        }
        events.push(button(pointer[pointer.len() - 1], false));
        frame(events);
        frame(vec![]);
        value
    }

    #[test]
    fn a_press_is_limited_and_a_drag_is_not() {
        for frames in [Frames::Separate, Frames::PressWithMove, Frames::MoveWithRelease, Frames::One] {
            let end = |from: f64, pointer: &[f64]| gesture(from, pointer, frames);
            assert_eq!(end(50.0, &[100.0]), 80.0, "{frames:?}");
            assert_eq!(end(50.0, &[0.0]), 20.0, "{frames:?}");
            assert_eq!(end(40.5, &[100.0]), 70.0, "{frames:?}");
            assert_eq!(end(50.0, &[60.0]), 60.0, "{frames:?}");
            assert_eq!(end(0.0, &[0.0, 100.0]), 100.0, "{frames:?}");
            assert_eq!(end(100.0, &[100.0, 50.0, 0.0]), 0.0, "{frames:?}");
            assert_eq!(end(50.0, &[100.0, 90.0]), 70.0, "{frames:?}");
        }
    }

    /// Runs `frames` on two sliders below each other, at 50, and returns their levels.
    fn two_sliders(frames: impl Fn(&dyn Fn(usize, f64) -> Pos2) -> Vec<Vec<Event>>) -> [f64; 2] {
        let ctx = Context::default();
        let mut values = [50.0; 2];
        let mut rects = [Rect::NOTHING; 2];
        let mut frame = |events: Vec<Event>| {
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(460.0, 300.0)));
            let mut output = ctx.run_ui(RawInput { screen_rect, events, ..Default::default() }, |ui| {
                for (value, rect) in values.iter_mut().zip(&mut rects) {
                    *rect = drop_slider(ui, value, 25.0).rect;
                }
            });
            output.textures_delta.clear();
            rects
        };
        frame(vec![]);
        let rects = frame(vec![]);
        let at = |i: usize, p: f64| {
            let (left, right) = (rects[i].left() + HANDLE_RADIUS + 2.0, rects[i].right() - HANDLE_RADIUS - 2.0);
            pos2(egui::lerp(left..=right, p as f32 / 100.0), rects[i].center().y)
        };
        for events in frames(&at) {
            frame(events);
        }
        frame(vec![]);
        values
    }

    fn click(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
    }

    #[test]
    fn only_the_primary_button_between_press_and_release_counts() {
        use PointerButton::{Primary, Secondary};
        // Moving on after the release, within the same frame.
        let levels = two_sliders(|at| {
            let (on, off) = (at(0, 60.0), at(0, 0.0));
            vec![
                vec![Event::PointerMoved(on)],
                vec![click(on, Primary, true)],
                vec![click(on, Primary, false), Event::PointerMoved(off)],
            ]
        });
        assert_eq!(levels, [60.0, 50.0]);
        // Released on one slider and pressed on the other in one frame.
        let levels = two_sliders(|at| {
            let (a, b) = (at(0, 60.0), at(1, 90.0));
            vec![
                vec![Event::PointerMoved(a)],
                vec![click(a, Primary, true)],
                vec![click(a, Primary, false), Event::PointerMoved(b), click(b, Primary, true)],
                vec![click(b, Primary, false)],
            ]
        });
        assert_eq!(levels, [60.0, 80.0]);
        let levels = two_sliders(|at| {
            let (a, b) = (at(0, 100.0), at(0, 60.0));
            vec![
                vec![Event::PointerMoved(a)],
                vec![click(a, Secondary, true)],
                vec![Event::PointerMoved(b)],
                vec![click(b, Secondary, false)],
            ]
        });
        assert_eq!(levels, [50.0, 50.0], "secondary button");
        // Space on a selected slider is not a press under the resting pointer.
        let levels = two_sliders(|at| {
            let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
            vec![vec![Event::PointerMoved(at(0, 70.0))], vec![key(egui::Key::Tab)], vec![], vec![key(egui::Key::Space)]]
        });
        assert_eq!(levels, [50.0, 50.0], "Space");
    }
}
