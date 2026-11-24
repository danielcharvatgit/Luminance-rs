//! When the main menu and its submenus open and close.
//!
//! egui's own submenus open under a resting pointer even while another
//! element is selected with the keyboard, and close as soon as the pointer is
//! not moving fast enough towards them. Here:
//!
//!  * the submenu of the selected element is open; a pointer that only rests
//!    somewhere changes nothing, one that moves takes over;
//!  * hovering opens a submenu only between the end of its label and the
//!    arrow, so passing over the words does not cover the menu;
//!  * pressing an entry rolls its submenu out, pressing it again rolls it in;
//!  * a menu closes by itself once nothing in it is selected and the pointer
//!    has been away for a moment.

use eframe::egui::containers::menu::{menu_style, MenuState, SubMenu, SubMenuButton};
use eframe::egui::{
    self, pos2, Align, Context, FocusDirection, Frame, Id, Key, LayerId, Layout, Popup, PopupCloseBehavior, PopupKind,
    Pos2, Rect, RectAlign, Response, RichText, Ui, Vec2,
};

/// How long the pointer may be away before a menu closes, in seconds.
const GRACE: f64 = 0.6;
/// The pointer still counts as "on" a menu this close to it: bridges the gap
/// between a button and the menu it opened.
const REACH: f32 = 10.0;
/// How long the pointer may stop on its way to a submenu before it no longer
/// counts as heading there, in seconds.
const PAUSE: f64 = 1.0;

/// The submenu that is rolled out.
struct Open {
    id: Id,
    button: Id,
    button_rect: Rect,
    rect: Option<Rect>,
    layer: Option<LayerId>,
    /// Its entries, once shown.
    items: Vec<Id>,
    /// Select the first entry as soon as there is one (Enter, right arrow).
    enter: bool,
    /// Placed below or above its button for lack of room beside it, over the
    /// other entries of the menu.
    covers_menu: bool,
    /// The entry was pressed, not only hovered: the next press rolls it in.
    pressed: bool,
    /// Where the pointer was last on the button: it sets out from there.
    from: Option<Pos2>,
    /// How close it has come to the submenu since, and when.
    closest: (f32, f64),
    left_at: Option<f64>,
}

/// State of the main menu while it is open.
#[derive(Default)]
pub struct Menus {
    open: Option<Open>,
    /// The submenu that a press rolled in: hovering does not roll it out again
    /// until the pointer has left its button.
    rolled_in: Option<Id>,
    /// The submenu button that had the selection in the last frame.
    selected: Option<Id>,
    pointer: Option<Pos2>,
    /// The pointer moved in this frame.
    moved: bool,
    /// The last pointer input was a touch: a lifted finger hovers nowhere.
    touch: bool,
    left_at: Option<f64>,
}

/// What a submenu's button knows when deciding whether to roll out.
struct Trigger {
    /// The button was selected in this frame.
    gained_focus: bool,
    /// Pressed with the pointer or a key.
    pressed: bool,
    /// The pointer is between the end of the label and the arrow.
    hovered: bool,
    pointer_moved: bool,
    /// Some element of the window is selected.
    selection: bool,
}

fn rolls_out(t: &Trigger) -> bool {
    t.gained_focus || t.pressed || (t.hovered && (t.pointer_moved || !t.selection))
}

/// Updates since when a menu is abandoned; true once it has been for [`GRACE`].
fn expired(left_at: &mut Option<f64>, in_use: bool, now: f64) -> bool {
    if in_use {
        *left_at = None;
        return false;
    }
    now - *left_at.get_or_insert(now) >= GRACE
}

/// The part of a submenu's button that opens it on hover: from the end of the
/// label to the right edge, where the arrow is.
fn hover_zone(button: Rect, padding: f32, label_width: f32) -> Rect {
    let start = (button.left() + padding + label_width).min(button.right());
    Rect::from_min_max(pos2(start, button.top()), button.max)
}

impl Menus {
    /// Call once per frame before the menu's entries.
    pub fn begin(&mut self, ctx: &Context) {
        let (pos, touched, moved) = ctx.input(|i| {
            let has = |f: fn(&egui::Event) -> bool| i.raw.events.iter().any(f);
            (
                i.pointer.hover_pos(),
                has(|e| matches!(e, egui::Event::Touch { .. })),
                has(|e| matches!(e, egui::Event::PointerMoved(_))),
            )
        });
        if touched || moved {
            self.touch = touched;
        }
        self.moved = pos.is_some() && self.pointer.is_some() && pos != self.pointer;
        self.pointer = pos.or(self.pointer);
    }

    /// The menu is closed: forget everything.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A button in the main menu with a submenu of radio buttons. Returns its
    /// response and the entry that was chosen.
    pub fn submenu(&mut self, ui: &mut Ui, label: &str, hint: Option<&str>, choices: &[(&str, bool)]) -> (Response, Option<usize>) {
        let ctx = ui.ctx().clone();
        let next_id = SubMenu::id_from_widget_id(ui.next_auto_id());
        let inactive = ui.visuals().widgets.inactive;
        if self.is_open(next_id) {
            ui.visuals_mut().widgets.inactive = ui.visuals().widgets.open;
        }
        let button = ui.add(egui::Button::new(label).right_text(SubMenuButton::arrow_atom(None)));
        ui.visuals_mut().widgets.inactive = inactive;
        let id = SubMenu::id_from_widget_id(button.id);

        let focused = ctx.memory(|m| m.focused());
        let font = egui::TextStyle::Button.resolve(ui.style());
        let label_width = ui.painter().layout_no_wrap(label.into(), font, egui::Color32::WHITE).size().x;
        let zone = hover_zone(button.rect, ui.spacing().button_padding.x, label_width);
        let hover = ctx.pointer_hover_pos();
        let now = ui.input(|i| i.time);
        // On the way to a submenu the pointer crosses the entries below: that
        // must not open theirs.
        let on_the_way = self.open.as_ref().is_some_and(|o| o.id != id && o.on_the_way(hover, now));
        if self.rolled_in == Some(id) && !hover.is_some_and(|p| button.rect.contains(p)) {
            self.rolled_in = None;
        }
        let hovered = !on_the_way
            && self.rolled_in != Some(id)
            && hover.is_some_and(|p| zone.contains(p) && ctx.layer_id_at(p) == Some(ui.layer_id()));
        let gained_focus = button.has_focus() && self.selected != Some(button.id);
        if button.has_focus() {
            self.selected = Some(button.id);
        } else if self.selected == Some(button.id) {
            self.selected = None;
        }
        let enter = button.has_focus()
            && ui.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        // Keys also "click" a button: only the pointer rolls a submenu in.
        let pointer_press = button.clicked() && ui.input(|i| i.pointer.primary_released());
        if pointer_press && self.open.as_ref().is_some_and(|o| o.id == id && o.pressed) {
            self.open = None;
            self.rolled_in = Some(id);
            // This click was handled here: it must not close the main menu.
            MenuState::mark_shown(&ctx, id);
            MenuState::from_ui(ui, |state, _| state.open_item = Some(id));
            return (button, None);
        }
        let trigger = Trigger {
            gained_focus,
            pressed: button.clicked() || enter,
            hovered,
            pointer_moved: self.moved,
            selection: focused.is_some(),
        };
        if button.enabled() && rolls_out(&trigger) {
            if (pointer_press || hovered && self.moved) && focused.is_some_and(|f| f != button.id) {
                // The pointer takes over from the keyboard.
                ctx.memory_mut(|m| focused.into_iter().for_each(|f| m.surrender_focus(f)));
            }
            if !self.is_open(id) {
                self.open = Some(Open {
                    id,
                    button: button.id,
                    button_rect: button.rect,
                    rect: None,
                    layer: None,
                    items: Vec::new(),
                    enter: false,
                    covers_menu: false,
                    pressed: false,
                    from: None,
                    closest: (f32::INFINITY, 0.0),
                    left_at: None,
                });
            }
        }
        let Some(open) = self.open.as_mut().filter(|o| o.id == id) else { return (button, None) };
        if !button.enabled() {
            self.open = None;
            return (button, None);
        }
        open.button_rect = button.rect;
        open.pressed |= pointer_press;
        open.follow(hover, now);
        if enter {
            open.enter = true;
            // Keep the arrow key from moving the selection as well.
            ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
        }

        // Selecting another element closes it at once, a pointer that went
        // elsewhere after a moment.
        let focused = ctx.memory(|m| m.focused());
        let selected = focused.is_some_and(|f| f == open.button || open.items.contains(&f));
        let in_use = selected || self.touch || open.under(hover, now);
        if (focused.is_some() && !selected) || expired(&mut open.left_at, in_use, now) {
            self.open = None;
            return (button, None);
        }
        if !in_use || open.on_the_way(hover, now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        // As egui's SubMenu places it: the first entry level with the button.
        let margin = Frame::menu(ui.style()).total_margin().sum();
        let mut anchor = button.clone();
        anchor.interact_rect = anchor.interact_rect.expand2(Vec2::new(0.0, margin.y * 0.5));
        let mut items = Vec::new();
        let mut chosen = None;
        let shown = Popup::from_response(&anchor)
            .id(id)
            .kind(PopupKind::Menu)
            .open(true)
            .align(RectAlign::RIGHT_START)
            .layout(Layout::top_down_justified(Align::Min))
            .gap(margin.x * 0.5 + 2.0)
            .style(menu_style)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .show(|ui| {
                if open.covers_menu {
                    // As wide as the menu, so that no other entry sticks out.
                    ui.set_min_width(open.button_rect.width());
                }
                if let Some(hint) = hint {
                    ui.label(RichText::new(hint).small().weak());
                }
                for (i, (text, selected)) in choices.iter().enumerate() {
                    let entry = ui.radio(*selected, *text);
                    items.push(entry.id);
                    if entry.clicked() {
                        chosen = Some(i);
                    }
                }
            });
        if let Some(shown) = shown {
            // Tells the main menu that clicks are handled here.
            MenuState::from_ui(ui, |state, _| state.open_item = Some(id));
            // A press on the main menu raises it: keep the submenu above it.
            ctx.set_sublayer(ui.layer_id(), shown.response.layer_id);
            let rect = shown.response.rect;
            open.covers_menu = rect.left() < button.rect.right() - 1.0 && rect.right() > button.rect.left() + 1.0;
            open.rect = Some(rect);
            open.layer = Some(shown.response.layer_id);
            if open.enter {
                open.enter = false;
                if let Some(first) = items.first() {
                    ctx.memory_mut(|m| m.request_focus(*first));
                }
            }
            open.items = items;
            let menu = ctx.read_response(egui::containers::menu::find_menu_root(ui).unique_id);
            let outside = shown.response.clicked_elsewhere() && menu.is_none_or(|m| m.clicked_elsewhere());
            if chosen.is_some() || outside {
                ui.close();
            }
        }
        (button, chosen)
    }

    fn is_open(&self, id: Id) -> bool {
        self.open.as_ref().is_some_and(|o| o.id == id)
    }

    /// Whether the main menu, shown at `rect` for `button`, should close:
    /// nothing in it is selected and the pointer has left it. Call after it
    /// was shown.
    pub fn abandoned(&mut self, ctx: &Context, button: &Response, rect: Rect, layer: LayerId) -> bool {
        let selected = ctx.memory(|m| m.focused()).is_some_and(|f| {
            f == button.id
                || ctx.read_response(f).is_some_and(|r| {
                    r.layer_id == layer || self.open.as_ref().is_some_and(|o| o.layer == Some(r.layer_id))
                })
        });
        let hover = ctx.pointer_hover_pos();
        let now = ctx.input(|i| i.time);
        let near = |r: Rect| hover.is_some_and(|p| r.expand(REACH).contains(p));
        let hovered = near(rect) || near(button.rect) || self.open.as_ref().is_some_and(|o| o.under(hover, now));
        let in_use = selected || hovered || self.touch;
        if !in_use {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        expired(&mut self.left_at, in_use, now)
    }
}

impl Open {
    /// Notes where the pointer sets out from and whether it comes closer.
    fn follow(&mut self, pointer: Option<Pos2>, now: f64) {
        let Some(p) = pointer else { return };
        if self.button_rect.contains(p) {
            self.from = Some(p);
            self.closest = (f32::INFINITY, now);
        } else if let Some(rect) = self.rect {
            let distance = (rect.left() - p.x).max(p.x - rect.right()).max(0.0);
            if distance < self.closest.0 {
                self.closest = (distance, now);
            }
        }
    }

    /// The pointer is between the button and the submenu; beside the menu only
    /// while it keeps approaching the submenu.
    fn on_the_way(&self, pointer: Option<Pos2>, now: f64) -> bool {
        let (Some(p), Some(rect)) = (pointer, self.rect) else { return false };
        if self.covers_menu {
            // Below its button it is as wide as the menu: everything from the
            // button to its far edge is one column.
            return self.button_rect.union(rect).contains(p) || rect.expand(REACH).contains(p);
        }
        now - self.closest.1 < PAUSE && self.from.is_some_and(|from| towards(from, rect, p))
    }

    /// The pointer is on the submenu, on its button or between the two.
    fn under(&self, pointer: Option<Pos2>, now: f64) -> bool {
        let Some(p) = pointer else { return false };
        let Some(rect) = self.rect else { return true };
        self.on_the_way(pointer, now) || self.button_rect.expand(2.0).contains(p) || rect.expand(REACH).contains(p)
    }
}

/// Whether `p` lies on a straight way from `from` to some point of `rect`,
/// which is entirely to the left or to the right of `from`.
fn towards(from: Pos2, rect: Rect, p: Pos2) -> bool {
    let edge = if rect.right() < from.x { rect.right() } else { rect.left() };
    let done = (p.x - from.x) / (edge - from.x);
    if !(done > 0.0 && done <= 1.0) {
        return false;
    }
    let y = from.y + (p.y - from.y) / done;
    (rect.top() - REACH..=rect.bottom() + REACH).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{vec2, Event, Modifiers, PointerButton, RawInput};

    /// A main menu with two submenus and a plain entry, driven frame by frame.
    struct Sim {
        ctx: Context,
        menus: Menus,
        time: f64,
        size: Vec2,
        /// Left edge of the button that opens the menu.
        left: f32,
        opener: Rect,
        buttons: Vec<Response>,
        plain: Option<Response>,
        chosen: Option<(usize, usize)>,
        shown: bool,
    }

    impl Sim {
        fn new(size: Vec2, left: f32) -> Self {
            let mut sim = Sim {
                ctx: Context::default(),
                menus: Menus::default(),
                time: 0.0,
                size,
                left,
                opener: Rect::NOTHING,
                buttons: Vec::new(),
                plain: None,
                chosen: None,
                shown: false,
            };
            sim.frame(vec![]);
            sim.frame(vec![]);
            sim
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.02;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let left = self.left;
            let Sim { ctx, menus, opener, buttons, plain, chosen, shown, .. } = self;
            let mut output = ctx.clone().run_ui(input, |ui| {
                let place = Rect::from_min_size(pos2(left, 10.0), vec2(40.0, 24.0));
                let button = ui.put(place, egui::Button::new("Main"));
                *opener = button.rect;
                let menu = Popup::menu(&button).show(|ui| {
                    ui.set_min_width(260.0);
                    menus.begin(ui.ctx());
                    buttons.clear();
                    for (i, label) in ["Darkest Level", "Dimming Method"].into_iter().enumerate() {
                        let (r, c) = menus.submenu(ui, label, Some("How dark the screen gets at the left end"), &[("a", true), ("b", false), ("c", false)]);
                        buttons.push(r);
                        if let Some(c) = c {
                            *chosen = Some((i, c));
                        }
                    }
                    *plain = Some(ui.button("Plain"));
                });
                *shown = menu.is_some();
                match menu {
                    Some(m) => {
                        if menus.abandoned(ui.ctx(), &button, m.response.rect, m.response.layer_id) {
                            Popup::close_id(ui.ctx(), Popup::default_response_id(&button));
                        }
                    }
                    None => menus.reset(),
                }
            });
            // Nothing is painted here.
            output.textures_delta.clear();
        }

        fn wait(&mut self, seconds: f64) {
            for _ in 0..(seconds / 0.02) as usize {
                self.frame(vec![]);
            }
        }

        fn point(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.wait(0.1);
        }

        fn click(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let modifiers = Modifiers::NONE;
                self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }]);
            }
            self.wait(0.1);
        }

        fn key(&mut self, key: Key) {
            for pressed in [true, false] {
                let modifiers = Modifiers::NONE;
                self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
            }
            self.wait(0.1);
        }

        /// Which submenu is rolled out.
        fn open(&self) -> Option<usize> {
            let id = self.menus.open.as_ref()?.button;
            self.buttons.iter().position(|b| b.id == id)
        }

        fn arrow(&self, i: usize) -> Pos2 {
            self.buttons[i].rect.right_center() - vec2(6.0, 0.0)
        }

        fn words(&self, i: usize) -> Pos2 {
            self.buttons[i].rect.left_center() + vec2(12.0, 0.0)
        }
    }

    fn opened(size: Vec2) -> Sim {
        opened_at(size, 8.0)
    }

    fn opened_at(size: Vec2, left: f32) -> Sim {
        let mut sim = Sim::new(size, left);
        sim.click(sim.opener.center());
        assert!(sim.shown && sim.open().is_none());
        sim
    }

    const WIDE: Vec2 = vec2(900.0, 500.0);
    /// No room beside the menu: submenus drop below their button.
    const NARROW: Vec2 = vec2(300.0, 500.0);

    #[test]
    fn hover_opens_only_between_the_label_and_the_arrow() {
        let mut sim = opened(WIDE);
        sim.point(sim.words(0));
        assert_eq!(sim.open(), None, "over the words");
        sim.point(sim.arrow(0));
        assert_eq!(sim.open(), Some(0), "over the arrow");
        sim.point(sim.arrow(1));
        assert_eq!(sim.open(), Some(1), "over the next arrow");
        let zone = hover_zone(Rect::from_min_max(pos2(10.0, 0.0), pos2(200.0, 20.0)), 2.0, 80.0);
        assert_eq!((zone.left(), zone.right()), (92.0, 200.0));
    }

    #[test]
    fn a_resting_pointer_does_not_beat_the_selection() {
        let mut sim = opened(WIDE);
        // The pointer rests on the second submenu while the first is selected.
        sim.point(sim.arrow(1));
        let first = sim.buttons[0].id;
        sim.ctx.memory_mut(|m| m.request_focus(first));
        sim.wait(0.1);
        assert_eq!(sim.open(), Some(0), "the selected element's submenu");
        sim.wait(2.0);
        assert_eq!(sim.open(), Some(0), "stays with the pointer resting elsewhere");
        // It moves: now the pointer decides.
        sim.point(sim.arrow(1) - vec2(3.0, 0.0));
        assert_eq!(sim.open(), Some(1));
        assert_eq!(sim.ctx.memory(|m| m.focused()), None, "selection given up");
    }

    #[test]
    fn selecting_a_plain_entry_closes_the_submenu() {
        let mut sim = opened(WIDE);
        sim.point(sim.arrow(0));
        assert_eq!(sim.open(), Some(0));
        let plain = sim.plain.as_ref().unwrap().id;
        sim.ctx.memory_mut(|m| m.request_focus(plain));
        sim.wait(0.1);
        assert_eq!(sim.open(), None);
        assert!(sim.shown, "the main menu has the selection");
    }

    #[test]
    fn moving_slowly_into_the_submenu_keeps_it_open() {
        for size in [WIDE, NARROW] {
            let mut sim = opened(size);
            let from = sim.arrow(0);
            sim.point(from);
            let target = sim.menus.open.as_ref().unwrap().rect.unwrap();
            // Also to the far side of a submenu below the button.
            let to = if size == WIDE { target.center() } else { target.left_center() + vec2(15.0, 0.0) };
            // Along the button first, then across to the submenu, 2 px at a time
            // with pauses longer than the grace.
            let corner = if size == WIDE { pos2(to.x.max(from.x), from.y) } else { from };
            for (a, b) in [(from, corner), (corner, to)] {
                let steps = ((b - a).length() / 2.0).ceil().max(1.0) as usize;
                for s in 1..=steps {
                    sim.frame(vec![Event::PointerMoved(a + (b - a) * (s as f32 / steps as f32))]);
                    if s % 10 == 0 {
                        sim.wait(GRACE * 1.5);
                    }
                    assert_eq!(sim.open(), Some(0), "{size:?}: closed at step {s}");
                }
            }
            sim.wait(3.0);
            assert_eq!(sim.open(), Some(0), "stays while hovered");
            // And an entry can be chosen, which closes everything.
            let entry = sim.ctx.read_response(sim.menus.open.as_ref().unwrap().items[1]).unwrap().rect.center();
            sim.click(entry);
            assert_eq!(sim.chosen, Some((0, 1)));
            assert!(!sim.shown);
        }
    }

    #[test]
    fn a_straight_way_to_the_submenu_does_not_open_another() {
        // In the app the menu is at the right edge: its submenus open to the
        // left of it, with the arrows on the right.
        for (left, to_the_left) in [(8.0, false), (750.0, true)] {
            for speed in [1.0, 6.0, 20.0] {
                for last in [false, true] {
                    let mut sim = opened_at(WIDE, left);
                    let from = sim.arrow(0);
                    sim.point(from);
                    let rect = sim.menus.open.as_ref().unwrap().rect.unwrap();
                    assert_eq!(rect.right() < sim.buttons[0].rect.left(), to_the_left);
                    let y = if last { rect.bottom() - 8.0 } else { rect.top() + 8.0 };
                    let to = pos2(rect.center().x, y);
                    let steps = ((to - from).length() / speed).ceil() as usize;
                    for s in 1..=steps {
                        sim.frame(vec![Event::PointerMoved(from + (to - from) * (s as f32 / steps as f32))]);
                        if s == steps / 4 {
                            sim.wait(PAUSE * 0.8);
                        }
                        assert_eq!(sim.open(), Some(0), "left {left}, speed {speed}, last {last}: step {s} of {steps}");
                    }
                }
            }
            // Straight down to the next arrow still opens the next one.
            let mut sim = opened_at(WIDE, left);
            sim.point(sim.arrow(0));
            sim.point(sim.arrow(1));
            assert_eq!(sim.open(), Some(1));
        }
    }

    #[test]
    fn stopping_on_the_way_gives_the_submenu_up() {
        let start = || {
            let mut sim = opened_at(WIDE, 750.0);
            sim.point(sim.arrow(0));
            assert_eq!(sim.open(), Some(0));
            sim
        };
        // On the free part of the next entry: resting there, or moving about.
        let mut sim = start();
        let next = sim.arrow(1) - vec2(80.0, 0.0);
        sim.point(next);
        sim.wait(PAUSE + 0.1);
        assert_eq!(sim.open(), Some(1), "resting on the next entry");
        let mut sim = start();
        for s in 0..100 {
            sim.frame(vec![Event::PointerMoved(next + vec2((s % 20) as f32, 0.0))]);
        }
        assert_eq!(sim.open(), Some(1), "moving along the next entry");
        // On a plain entry only the submenu closes, off the menu everything.
        let mut sim = start();
        let plain = sim.plain.as_ref().unwrap().rect;
        sim.point(plain.left_center() + vec2(5.0, 0.0));
        sim.wait(PAUSE + GRACE + 0.1);
        assert!(sim.shown && sim.open().is_none(), "resting on a plain entry");
        let mut sim = start();
        sim.point(plain.left_bottom() + vec2(20.0, 30.0));
        sim.wait(PAUSE + GRACE + 0.1);
        assert!(!sim.shown, "resting below the menu");
    }

    #[test]
    fn menus_close_when_neither_selected_nor_hovered() {
        let mut sim = opened(WIDE);
        sim.wait(3.0);
        assert!(sim.shown, "the pointer is still on the button that opened it");
        sim.point(sim.arrow(0));
        // On another entry of the main menu: only the submenu closes.
        sim.point(sim.plain.as_ref().unwrap().rect.left_center() + vec2(5.0, 0.0));
        sim.wait(1.0);
        assert_eq!(sim.open(), None);
        assert!(sim.shown);
        sim.point(pos2(880.0, 480.0));
        assert!(sim.shown, "not at once");
        sim.wait(1.0);
        assert!(!sim.shown);

        // Selected: stays open wherever the pointer is.
        let mut sim = opened(WIDE);
        let plain = sim.plain.as_ref().unwrap().id;
        sim.ctx.memory_mut(|m| m.request_focus(plain));
        sim.point(pos2(880.0, 480.0));
        sim.wait(3.0);
        assert!(sim.shown);
    }

    /// Whether nothing covers any part of the rolled-out submenu.
    fn on_top(sim: &Sim) -> bool {
        let open = sim.menus.open.as_ref().unwrap();
        let rect = open.rect.unwrap().shrink(4.0);
        [rect.left_top(), rect.right_top(), rect.center(), rect.left_bottom(), rect.right_bottom()]
            .into_iter()
            .all(|p| sim.ctx.layer_id_at(p) == open.layer)
    }

    #[test]
    fn pressing_an_entry_again_rolls_its_submenu_in() {
        for (size, left) in [(WIDE, 8.0), (WIDE, 750.0), (NARROW, 8.0)] {
            // Pressing the words, without moving in between.
            let mut sim = opened_at(size, left);
            let words = sim.words(0);
            for press in 0..6 {
                sim.click(words);
                let expected = (press % 2 == 0).then_some(0);
                assert_eq!(sim.open(), expected, "{size:?} {left}: press {press}");
                assert!(sim.shown, "the main menu stays");
                assert!(expected.is_none() || on_top(&sim), "{size:?} {left}: below the menu at press {press}");
                sim.wait(2.0);
                assert_eq!(sim.open(), expected, "{size:?} {left}: later, press {press}");
            }

            // The arrow, where hovering has already rolled it out: the first
            // press keeps it.
            let mut sim = opened_at(size, left);
            let arrow = sim.arrow(0);
            sim.point(arrow);
            assert_eq!(sim.open(), Some(0));
            for press in 0..5 {
                sim.click(arrow);
                let expected = (press % 2 == 0).then_some(0);
                assert_eq!(sim.open(), expected, "{size:?} {left}: arrow, press {press}");
                assert!(expected.is_none() || on_top(&sim), "{size:?} {left}: arrow, below at {press}");
            }
            // Pressed once more it is rolled in, also while the pointer moves
            // about on the entry; coming back to the arrow rolls it out.
            sim.click(arrow);
            assert_eq!(sim.open(), None);
            for dx in 0..10 {
                sim.point(arrow - vec2(dx as f32 * 2.0, 0.0));
                assert_eq!(sim.open(), None, "{size:?} {left}: moving on the entry");
            }
            sim.point(sim.plain.as_ref().unwrap().rect.left_center() + vec2(5.0, 0.0));
            sim.point(arrow);
            assert_eq!(sim.open(), Some(0), "{size:?} {left}: back on the arrow");
        }
    }

    #[test]
    fn pressing_anywhere_in_the_menu_leaves_the_submenu_on_top() {
        for (size, left) in [(WIDE, 750.0), (NARROW, 8.0)] {
            let mut sim = opened_at(size, left);
            sim.click(sim.words(0));
            // The hint is no button: a press on it raises only its layer.
            let hint = sim.menus.open.as_ref().unwrap().rect.unwrap().center_top() + vec2(0.0, 12.0);
            sim.click(hint);
            assert!(sim.open() == Some(0) && on_top(&sim));
            // The frame of the main menu is no button either.
            let edge = sim.buttons[0].rect.left_center() - vec2(2.0, 0.0);
            sim.frame(vec![Event::PointerMoved(edge)]);
            let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
            sim.frame(vec![Event::PointerButton { pos: edge, button, pressed: true, modifiers }]);
            sim.frame(vec![]);
            assert!(sim.open().is_none() || on_top(&sim), "{size:?}");
        }
    }

    #[test]
    fn the_keyboard_opens_a_submenu_that_was_rolled_in() {
        let mut sim = opened(WIDE);
        sim.key(Key::ArrowDown);
        assert_eq!(sim.open(), Some(0));
        let words = sim.words(0);
        sim.click(words);
        sim.click(words);
        assert_eq!(sim.open(), None);
        let first = sim.buttons[0].id;
        for key in [Key::Enter, Key::ArrowRight] {
            sim.click(words);
            sim.click(words);
            sim.ctx.memory_mut(|m| m.request_focus(first));
            sim.wait(0.1);
            sim.key(key);
            let items = &sim.menus.open.as_ref().unwrap().items;
            assert_eq!(sim.ctx.memory(|m| m.focused()), Some(items[0]), "{key:?}");
            sim.key(Key::ArrowLeft);
        }
    }

    #[test]
    fn keyboard_enters_and_leaves_a_submenu() {
        let mut sim = opened(WIDE);
        sim.key(Key::ArrowDown);
        assert_eq!(sim.open(), Some(0), "the selected element's submenu");
        assert_eq!(sim.ctx.memory(|m| m.focused()), Some(sim.buttons[0].id));
        sim.key(Key::ArrowRight);
        let items = sim.menus.open.as_ref().unwrap().items.clone();
        assert_eq!(sim.ctx.memory(|m| m.focused()), Some(items[0]));
        sim.key(Key::ArrowDown);
        assert_eq!(sim.ctx.memory(|m| m.focused()), Some(items[1]));
        sim.key(Key::ArrowLeft);
        assert_eq!(sim.ctx.memory(|m| m.focused()), Some(sim.buttons[0].id));
        sim.key(Key::ArrowDown);
        assert_eq!(sim.open(), Some(1));
        sim.key(Key::Enter);
        sim.key(Key::ArrowDown);
        sim.key(Key::Enter);
        assert_eq!(sim.chosen, Some((1, 1)));
        assert!(!sim.shown);
    }

    #[test]
    fn a_lifted_finger_does_not_close_the_menu() {
        let mut sim = opened(WIDE);
        let pos = sim.words(0);
        let touch = |phase| Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        };
        sim.frame(vec![touch(egui::TouchPhase::Start), Event::PointerMoved(pos)]);
        sim.frame(vec![touch(egui::TouchPhase::End), Event::PointerGone]);
        sim.wait(3.0);
        assert!(sim.shown);
    }
}
