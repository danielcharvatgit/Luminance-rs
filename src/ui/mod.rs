//! Main window (egui).
//!
//! The window draws its own title bar (as GNOME's header bars do): the
//! refresh button and the main menu sit next to the window controls. On
//! macOS the system's traffic-light buttons are kept and the bar is drawn
//! under the transparent native title bar.

mod help;
mod markup;
mod menus;
mod theme;
mod widgets;

use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use eframe::egui::{self, vec2, Align, Color32, CursorIcon, Layout, RichText};

use crate::app::{CoreHandle as Core, Shared, Snapshot, UiMsg};
use crate::config::{APP_ID, APP_NAME, DESCRIPTION, TECHNICAL_NAME, VERSION};
use crate::dim::Technique;
use crate::hw::Issue;
use crate::settings::{Settings, Theme};
use widgets::TitleIcon;

/// Largest width of the display list, like the GTK version's clamp.
const MAX_CONTENT_WIDTH: f32 = 640.0;
/// Height of the title bar.
const TITLE_BAR_HEIGHT: f32 = 46.0;
/// Width of the invisible border that resizes the undecorated window.
const RESIZE_BORDER: f32 = 5.0;
/// The window draws its own title bar and window controls.
const CUSTOM_DECORATIONS: bool = cfg!(not(target_os = "macos"));
/// Room for the macOS traffic-light buttons on the left of the title bar.
const MACOS_BUTTONS_WIDTH: f32 = if cfg!(target_os = "macos") { 72.0 } else { 0.0 };

/// Window icon (X11, Windows): the application icon rendered at 128 px as raw
/// RGBA, so no image decoder is needed. Regenerate it after changing the SVG:
/// `rsvg-convert -w 128 -h 128 data/icons/$APP_ID.svg | convert png:- rgba:data/icons/$APP_ID-128.rgba`
const ICON_RGBA: &[u8] = include_bytes!("../../data/icons/cz.luminance_rs.Luminance_Rs-128.rgba");
const ICON_SIZE: u32 = 128;
const _: () = assert!(ICON_RGBA.len() == (ICON_SIZE * ICON_SIZE * 4) as usize);

/// How far the left/right arrow keys move the brightness of the primary
/// display when nothing in the window has the keyboard focus.
const ARROW_STEP: f64 = 2.0;

const DIM_FLOORS: [(&str, f64); 5] = [("5 %", 0.05), ("10 %", 0.10), ("20 %", 0.20), ("30 %", 0.30), ("50 %", 0.50)];
/// What "Darkest Level" does, shown in the menu.
const DARKEST_LEVEL_HINT: &str = "How dark the screen gets at the left end of the slider";
const TECHNIQUES: [(&str, Technique); 3] =
    [("Automatic", Technique::Auto), ("Gamma Ramp", Technique::GammaOnly), ("Overlay", Technique::OverlayOnly)];
const THEMES: [(&str, Theme); 2] = [("Light", Theme::Light), ("Dark", Theme::Dark)];

/// "Darkest Level" only matters while extra dimming is on.
fn darkest_level_enabled(s: &Settings) -> bool {
    s.extra_dimming
}

fn help_label() -> &'static str {
    if cfg!(windows) {
        "Help"
    } else {
        "Permissions info"
    }
}

/// For each display: (the system's primary display, built in).
type DisplayRoles = [(bool, bool)];

/// The primary display: the one the system calls primary (Windows), else the
/// built-in panel, else the first display.
fn primary_display(roles: &DisplayRoles) -> Option<usize> {
    if roles.is_empty() {
        return None;
    }
    let os_primary = roles.iter().position(|&(primary, _)| primary);
    Some(os_primary.or_else(|| roles.iter().position(|&(_, internal)| internal)).unwrap_or(0))
}

/// The displays the left/right arrow keys change: only the primary one,
/// or all of them while their brightness is linked.
fn arrow_targets(roles: &DisplayRoles, linked: bool) -> Vec<usize> {
    match primary_display(roles) {
        None => Vec::new(),
        Some(_) if linked => (0..roles.len()).collect(),
        Some(primary) => vec![primary],
    }
}

/// A level moved by `steps` arrow key presses (negative: darker). From an odd
/// level the first press only goes to the next even one.
fn arrow_level(level: f64, steps: f64) -> f64 {
    let level = level.round();
    let to_even = if level % ARROW_STEP == 0.0 { 0.0 } else { steps.signum() };
    (level + steps * ARROW_STEP - to_even).clamp(0.0, 100.0)
}

fn level_text(level: f64, zone: f64) -> String {
    if zone > 0.0 && zone < 100.0 && level < zone {
        format!("{level:.0}% · dimmed")
    } else {
        format!("{level:.0}%")
    }
}

/// How the window ended.
pub enum Closed {
    /// The user closed it; the application may keep running.
    ByUser,
    /// The application is ending.
    ByCore,
}

#[derive(Clone, Copy, PartialEq)]
enum Slider {
    Brightness(usize),
    Contrast(usize),
}

enum Dialog {
    About,
    Help { heading: &'static str, markup: String },
}

struct Window<'a> {
    core: Core,
    shared: Arc<Shared>,
    rx: &'a Receiver<UiMsg>,
    by_core: &'a Cell<bool>,
    dialog: Option<Dialog>,
    /// The slider being dragged and its value, which wins over the snapshot
    /// until the drag ends so that late updates from the core cannot make the
    /// handle jump back.
    drag: Option<(Slider, f64)>,
    /// The theme currently applied to the context.
    theme: Option<Theme>,
    icon: Option<egui::TextureHandle>,
    menus: menus::Menus,
    /// The notice about external monitors is shown in this window.
    notice: bool,
}

/// Shows the window until it is closed. Called on the main thread.
pub fn run_window(core: &Core, shared: &Arc<Shared>, rx: &Receiver<UiMsg>) -> Closed {
    let by_core = Cell::new(false);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        // Lets Wayland compositors find the .desktop file and its icon.
        .with_app_id(APP_ID)
        .with_icon(egui::IconData { rgba: ICON_RGBA.to_vec(), width: ICON_SIZE, height: ICON_SIZE })
        .with_inner_size([460.0, 440.0])
        .with_min_inner_size([340.0, 260.0]);
    viewport = if CUSTOM_DECORATIONS {
        viewport.with_decorations(false)
    } else {
        // macOS: native buttons over our own bar.
        viewport.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false)
    };
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let result = eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| {
            shared.set_egui(Some(cc.egui_ctx.clone()));
            Ok(Box::new(Window {
                core: core.clone(),
                shared: shared.clone(),
                rx,
                by_core: &by_core,
                dialog: None,
                drag: None,
                theme: None,
                icon: None,
                menus: menus::Menus::default(),
                notice: false,
            }))
        }),
    );
    shared.set_egui(None);
    if let Err(e) = result {
        eprintln!("luminance: cannot open the window: {e}");
    }
    if by_core.get() {
        Closed::ByCore
    } else {
        Closed::ByUser
    }
}

impl eframe::App for Window<'_> {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                UiMsg::Present => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                UiMsg::Quit => {
                    self.by_core.set(true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let snap = self.shared.snapshot();
        let ctx = ui.ctx().clone();
        if self.theme != Some(snap.settings.theme) {
            theme::apply(&ctx, snap.settings.theme);
            self.theme = Some(snap.settings.theme);
        }
        widgets::track_keyboard_focus(&ctx);
        self.shortcuts(ui);
        if CUSTOM_DECORATIONS {
            resize_borders(&ctx);
        }

        let colors = theme::colors(ui);
        let separator = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Panel::top("titlebar")
            .exact_size(TITLE_BAR_HEIGHT)
            .frame(egui::Frame::new().fill(colors.titlebar).stroke(separator).inner_margin(egui::Margin::symmetric(8, 0)))
            .show(ui, |ui| self.title_bar(ui, &snap));
        egui::CentralPanel::default().show(ui, |ui| {
            if snap.loading {
                loading(ui);
            } else if snap.displays.is_empty() {
                self.banner(ui, &snap);
                self.empty(ui, &snap);
            } else {
                self.displays(ui, &snap);
            }
        });
        self.arrow_keys(&ctx, &snap);
        self.show_dialog(&ctx);
        widgets::paint_focus_ring(&ctx);
    }
}

/// Resizing an undecorated window: dragging its outer few pixels.
fn resize_borders(ctx: &egui::Context) {
    use egui::viewport::ResizeDirection as D;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let rect = ctx.content_rect();
    let b = RESIZE_BORDER;
    let (left, right) = (pos.x < rect.left() + b, pos.x > rect.right() - b);
    let (top, bottom) = (pos.y < rect.top() + b, pos.y > rect.bottom() - b);
    let direction = match (left, right, top, bottom) {
        (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((D::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((D::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((D::North, CursorIcon::ResizeNorth)),
        (_, _, _, true) => Some((D::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((direction, cursor)) = direction {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

fn banner_text(issues: &[Issue]) -> Option<&'static str> {
    if issues.contains(&Issue::I2cPermissionDenied) {
        Some("No permission to control external monitors (DDC/CI)")
    } else if issues.contains(&Issue::I2cUnavailable) {
        Some("External monitors: i2c interface is not available")
    } else {
        None
    }
}

fn centered_column(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() / 3.0 - 40.0).max(12.0));
        add(ui);
    });
}

fn loading(ui: &mut egui::Ui) {
    centered_column(ui, |ui| {
        ui.add(egui::Spinner::new().size(32.0));
        ui.add_space(8.0);
        ui.label(RichText::new("Detecting displays…").weak());
    });
}

/// A frame with rounded corners and a soft shadow, as the cards and the
/// banner use.
fn raised_frame(fill: Color32, ui: &egui::Ui) -> egui::Frame {
    let colors = theme::colors(ui);
    egui::Frame::new()
        .fill(fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(10.0)
        .inner_margin(12.0)
        .shadow(egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: colors.shadow })
}

impl Window<'_> {
    fn shortcuts(&mut self, ui: &egui::Ui) {
        let (quit, refresh, escape) = ui.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::Q),
                i.key_pressed(egui::Key::F5) || (i.modifiers.command && i.key_pressed(egui::Key::R)),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if quit {
            self.core.quit();
        }
        if refresh {
            self.refresh();
        }
        if escape {
            self.dialog = None;
        }
    }

    /// Left/right arrow: the primary display (all displays while linked)
    /// darker/brighter, as long as no element
    /// (which may use the arrows itself) is selected and no menu or dialog is
    /// open. Called after the title bar is drawn: egui only knows about the
    /// menus that were already shown in this frame.
    fn arrow_keys(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let busy = snap.loading || self.drag.is_some() || self.dialog.is_some() || ctx.any_popup_open();
        if busy || ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        let presses = ctx.input(|i| {
            let count = |wanted| {
                let pressed = |e: &&egui::Event| {
                    matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
                        if *key == wanted && !modifiers.any())
                };
                i.events.iter().filter(pressed).count() as f64
            };
            count(egui::Key::ArrowRight) - count(egui::Key::ArrowLeft)
        });
        if presses == 0.0 {
            return;
        }
        let roles: Vec<(bool, bool)> = snap.displays.iter().map(|d| (d.primary, d.internal)).collect();
        let Some(primary) = primary_display(&roles) else { return };
        let targets = arrow_targets(&roles, snap.settings.brightness_linked);
        // Linked displays all take the primary's new level, as when its
        // slider is dragged.
        let level = arrow_level(snap.displays[primary].level, presses);
        if targets.iter().all(|&i| snap.displays[i].level == level) {
            return;
        }
        self.shared.update_snapshot(|s| {
            for &i in &targets {
                if let Some(d) = s.displays.get_mut(i) {
                    d.level = level;
                }
            }
        });
        self.core.run(move |ctrl| ctrl.set_level_linked(primary, level, false));
    }

    fn refresh(&self) {
        self.core.run(|ctrl| ctrl.refresh());
    }

    /// Changes a setting: shown at once, stored and applied by the core.
    fn settings(&self, f: impl Fn(&mut Settings) + Send + 'static) {
        self.shared.update_snapshot(|s| f(&mut s.settings));
        self.core.run(move |ctrl| ctrl.update_settings(f));
    }

    fn open_help(&mut self, snap: &Snapshot) {
        let (heading, markup) = help::text(snap);
        self.dialog = Some(Dialog::Help { heading, markup });
    }

    fn app_icon(&mut self, ctx: &egui::Context) -> egui::TextureId {
        self.icon
            .get_or_insert_with(|| {
                let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE as usize; 2], ICON_RGBA);
                ctx.load_texture("app-icon", image, egui::TextureOptions::LINEAR)
            })
            .id()
    }

    /// The header bar: icon, refresh, title, menu and the window controls.
    fn title_bar(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let bar = ui.max_rect();
        // Dragging the empty part moves the window; double-click maximizes.
        // Registered first, so the buttons on top of it win.
        // Not focusable: Tab goes straight to the buttons.
        let drag = ui.interact(bar, egui::Id::unique("titlebar-drag"), egui::Sense::CLICK | egui::Sense::DRAG);
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }

        let left_group = ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(MACOS_BUTTONS_WIDTH);
            let icon = self.app_icon(ui.ctx());
            ui.add(egui::Image::new(egui::load::SizedTexture::new(icon, vec2(22.0, 22.0))));
            ui.add_space(4.0);
            if widgets::title_button(ui, TitleIcon::Refresh, "Refresh Displays").clicked() {
                self.refresh();
            }
            ui.min_rect().right()
        });

        // The right-hand group is laid out left to right, so that Tab visits
        // the buttons in reading order: menu, minimize, maximize, close.
        let controls = if CUSTOM_DECORATIONS { 3 } else { 0 };
        let width = (1 + controls) as f32 * 36.0 + if CUSTOM_DECORATIONS { 6.0 } else { 0.0 };
        let right = egui::Rect::from_min_max(egui::pos2(bar.right() - width, bar.top()), bar.max);
        self.title_text(ui, bar, left_group.inner, right.left());
        ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let menu = widgets::title_button(ui, TitleIcon::Menu, "Main Menu");
            let shown = egui::Popup::menu(&menu).show(|ui| {
                ui.set_min_width(260.0);
                self.menus.begin(ui.ctx());
                self.menu(ui, snap);
            });
            match shown {
                Some(shown) => {
                    if self.menus.abandoned(ui.ctx(), &menu, shown.response.rect, shown.response.layer_id) {
                        egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&menu));
                    }
                }
                None => self.menus.reset(),
            }
            if CUSTOM_DECORATIONS {
                ui.add_space(6.0);
                if widgets::title_button(ui, TitleIcon::Minimize, "Minimize").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                let (icon, tip) =
                    if maximized { (TitleIcon::Restore, "Restore") } else { (TitleIcon::Maximize, "Maximize") };
                if widgets::title_button(ui, icon, tip).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                if widgets::title_button(ui, TitleIcon::Close, "Close").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }

    /// The window title, centered, but never under the buttons: in a narrow
    /// window it moves into the free space between them, and is shortened
    /// with "…" when even that is too small.
    fn title_text(&self, ui: &egui::Ui, bar: egui::Rect, left_end: f32, right_start: f32) {
        let font = egui::FontId::proportional(15.0);
        let color = ui.visuals().strong_text_color();
        let full = ui.painter().layout_no_wrap(APP_NAME.into(), font.clone(), color);
        let Some((start, end, shorten)) =
            widgets::title_span(bar.left(), bar.right(), left_end, right_start, full.size().x)
        else {
            return;
        };
        let galley = if shorten {
            let mut job = egui::text::LayoutJob::simple_singleline(APP_NAME.into(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(end - start);
            ui.painter().layout_job(job)
        } else {
            full
        };
        let pos = egui::pos2(start, bar.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(bar).galley(pos, galley, color);
    }

    fn menu(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let s = &snap.settings;
        let mut extra = s.extra_dimming;
        if widgets::checkbox(ui, &mut extra, "Extra Dimming Below Minimum").changed() {
            self.settings(move |s| s.extra_dimming = extra);
        }
        // Only extra dimming goes below the hardware minimum.
        ui.add_enabled_ui(darkest_level_enabled(s), |ui| {
            let choices = DIM_FLOORS.map(|(label, value)| (label, (s.dim_floor - value).abs() < 0.001));
            let (button, chosen) = self.menus.submenu(ui, "Darkest Level", Some(DARKEST_LEVEL_HINT), &choices);
            if let Some(i) = chosen {
                self.settings(move |s| s.dim_floor = DIM_FLOORS[i].1);
            }
            button.on_disabled_hover_text("Turn on Extra Dimming Below Minimum to use it");
        });
        ui.add_enabled_ui(snap.technique_choice, |ui| {
            let choices = TECHNIQUES.map(|(label, technique)| (label, s.technique == technique));
            if let (_, Some(i)) = self.menus.submenu(ui, "Dimming Method", None, &choices) {
                self.settings(move |s| s.technique = TECHNIQUES[i].1);
            }
        });
        ui.separator();

        let choices = THEMES.map(|(label, theme)| (label, s.theme == theme));
        if let (_, Some(i)) = self.menus.submenu(ui, "Appearance", None, &choices) {
            self.settings(move |s| s.theme = THEMES[i].1);
        }
        let mut hide_contrast = s.contrast_hidden;
        if widgets::checkbox(ui, &mut hide_contrast, "Hide Contrast Controls").changed() {
            self.settings(move |s| s.contrast_hidden = hide_contrast);
        }
        // Only where the lid state can be read (not on Windows).
        if crate::lid::SUPPORTED {
            let mut hide_internal = s.hide_internal_if_lid_closed;
            if widgets::checkbox(ui, &mut hide_internal, "Hide Built-in Display When Lid Is Closed").changed() {
                self.settings(move |s| s.hide_internal_if_lid_closed = hide_internal);
            }
        }
        ui.separator();

        if ui.button(help_label()).clicked() {
            self.open_help(snap);
            ui.close();
        }
        if ui.button(format!("About {APP_NAME}")).clicked() {
            self.dialog = Some(Dialog::About);
            ui.close();
        }
        if ui.button("Quit").clicked() {
            self.core.quit();
            ui.close();
        }
    }

    /// The permission banner: a raised card with a Help and a close button.
    /// Shown only the first time it applies; the menu has the same help.
    fn banner(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        let Some(text) = banner_text(&snap.issues) else { return };
        if self.shared.banner_dismissed.load(Ordering::Relaxed) {
            return;
        }
        if !self.notice {
            if snap.settings.ddc_notice_shown {
                return;
            }
            self.notice = true;
            self.settings(|s| s.ddc_notice_shown = true);
        }
        let colors = theme::colors(ui);
        ui.add_space(4.0);
        raised_frame(colors.banner, ui).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The buttons get their room first; the text wraps in the rest.
            // They are laid out left to right so Tab visits Help, then close.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let help_width = ui.painter().layout_no_wrap("Help".into(), font, Color32::WHITE).size().x
                + 2.0 * ui.spacing().button_padding.x;
            let buttons_width = help_width + ui.spacing().item_spacing.x + 30.0;
            egui::Sides::new().shrink_left().wrap().show(
                ui,
                |ui| {
                    ui.label(RichText::new("⚠").color(ui.visuals().warn_fg_color));
                    ui.add(egui::Label::new(RichText::new(text).strong()).wrap());
                },
                |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(buttons_width, 26.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            if ui.button("Help").clicked() {
                                self.open_help(snap);
                            }
                            if widgets::title_button(ui, TitleIcon::Close, "Dismiss").clicked() {
                                self.shared.banner_dismissed.store(true, Ordering::Relaxed);
                            }
                        },
                    );
                },
            );
        });
        ui.add_space(8.0);
    }

    fn empty(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        centered_column(ui, |ui| {
            ui.label(RichText::new("🖵").size(64.0).weak());
            ui.add_space(8.0);
            ui.heading("No Displays Found");
            ui.label(RichText::new("No display with controllable brightness was detected.").weak());
            ui.add_space(12.0);
            if ui.button(help_label()).clicked() {
                self.open_help(snap);
            }
        });
    }

    fn displays(&mut self, ui: &mut egui::Ui, snap: &Snapshot) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                let width = (ui.available_width() - 12.0).min(MAX_CONTENT_WIDTH);
                let margin = (ui.available_width() - width) / 2.0;
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.add_space(4.0);
                        self.banner(ui, snap);
                        for (index, _) in snap.displays.iter().enumerate() {
                            self.card(ui, snap, index);
                            ui.add_space(10.0);
                        }
                        if snap.displays.len() > 1 {
                            let mut linked = snap.settings.brightness_linked;
                            if widgets::checkbox(ui, &mut linked, "Link brightness of all displays").changed() {
                                self.settings(move |s| s.brightness_linked = linked);
                            }
                            ui.add_space(4.0);
                        }
                        let footer = match &snap.dimming {
                            Some(d) => format!("Software dimming: {d}"),
                            None => "Software dimming is not available in this session".into(),
                        };
                        ui.vertical_centered(|ui| ui.label(RichText::new(footer).small().weak()));
                        ui.add_space(8.0);
                    });
                });
            });
    }

    /// Value shown by a slider: the dragged value while dragging.
    fn value(&self, slider: Slider, from_core: f64) -> f64 {
        match self.drag {
            Some((s, v)) if s == slider => v,
            _ => from_core,
        }
    }

    fn slider(&mut self, ui: &mut egui::Ui, slider: Slider, icon: &str, tooltip: &str, value: f64, zone: f64) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).weak()).on_hover_text(tooltip);
            let mut v = self.value(slider, value);
            let mut response = widgets::drop_slider(ui, &mut v, zone);
            response = response.on_hover_text(if zone > 0.0 && zone < 100.0 {
                "Left of the mark the screen is dimmed in software, below the hardware minimum"
            } else {
                tooltip
            });
            if response.dragged() {
                self.drag = Some((slider, v));
            } else if self.drag.is_some_and(|(s, _)| s == slider) {
                self.drag = None;
            }
            if response.changed() {
                let v = v.round();
                self.shared.update_snapshot(|s| match slider {
                    Slider::Brightness(i) => {
                        let linked = s.settings.brightness_linked;
                        for (j, d) in s.displays.iter_mut().enumerate() {
                            if j == i || linked {
                                d.level = v;
                            }
                        }
                    }
                    Slider::Contrast(i) => {
                        if let Some(c) = s.displays.get_mut(i).and_then(|d| d.contrast.as_mut()) {
                            *c = v;
                        }
                    }
                });
                match slider {
                    Slider::Brightness(i) => self.core.run(move |ctrl| ctrl.set_level_linked(i, v, false)),
                    Slider::Contrast(i) => self.core.run(move |ctrl| {
                        ctrl.set_contrast(i, v, false);
                    }),
                }
            }
        });
    }

    fn card(&mut self, ui: &mut egui::Ui, snap: &Snapshot, index: usize) {
        let d = &snap.displays[index];
        let colors = theme::colors(ui);
        raised_frame(colors.card, ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let level = self.value(Slider::Brightness(index), d.level);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if d.internal { "💻" } else { "🖵" }).size(28.0));
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(RichText::new(&d.name).strong()).truncate());
                    ui.add(egui::Label::new(RichText::new(&d.kind).small().weak()).truncate());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(level_text(level, d.zone)).monospace().weak());
                });
            });
            ui.add_space(4.0);
            self.slider(ui, Slider::Brightness(index), "🔆", "Brightness", d.level, d.zone);
            if let (Some(contrast), false) = (d.contrast, snap.settings.contrast_hidden) {
                self.slider(ui, Slider::Contrast(index), "🌙", "Contrast", contrast, 0.0);
            }
        });
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.dialog else { return };
        let response = egui::Modal::new(egui::Id::unique("luminance-dialog")).show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 64.0).clamp(200.0, 460.0));
            let mut close = false;
            match dialog {
                Dialog::About => about(ui),
                Dialog::Help { heading, markup } => {
                    ui.heading(*heading);
                    ui.add_space(8.0);
                    let max_height = (ctx.content_rect().height() - 140.0).max(120.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                        .show(ui, |ui| {
                            let job = markup::layout(markup, ui.style());
                            ui.add(egui::Label::new(job).selectable(true).wrap());
                        });
                }
            }
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button("Close").clicked();
            });
            close
        });
        if response.inner || response.should_close() {
            self.dialog = None;
        }
    }
}

fn about(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("🔆").size(48.0).color(Color32::from_rgb(0xf6, 0xc0, 0x3b)));
        ui.heading(RichText::new(APP_NAME).strong());
        ui.label(RichText::new(format!("{TECHNICAL_NAME} {VERSION}")).weak());
        let package = crate::package::current();
        ui.add_space(8.0);
        ui.label(format!("Package: {}", package.kind));
        ui.label(RichText::new(package.name).monospace());
        ui.add_space(8.0);
        ui.label(DESCRIPTION);
        ui.add_space(8.0);
        ui.label("Luminance Rust contributors");
        ui.hyperlink_to("GNU General Public License, version 3 or later", "https://www.gnu.org/licenses/gpl-3.0.html");
        ui.add_space(8.0);
        ui.label(RichText::new("Based on").weak());
        ui.hyperlink_to("Luminance by Swapnil Devesh", "https://github.com/sidevesh/Luminance");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_step_and_stop_at_the_ends() {
        assert_eq!(arrow_level(50.0, 1.0), 52.0);
        assert_eq!(arrow_level(50.0, -1.0), 48.0);
        assert_eq!(arrow_level(50.4, 3.0), 56.0);
        assert_eq!(arrow_level(1.0, -1.0), 0.0);
        assert_eq!(arrow_level(99.0, 1.0), 100.0);
        // Odd: to the next even level first, then in steps of two.
        assert_eq!(arrow_level(51.0, 1.0), 52.0);
        assert_eq!(arrow_level(51.0, -1.0), 50.0);
        assert_eq!(arrow_level(51.0, 2.0), 54.0);
        assert_eq!(arrow_level(51.0, -3.0), 46.0);
        for level in 0..=100 {
            for steps in [-2.0, -1.0, 1.0, 2.0] {
                assert_eq!(arrow_level(f64::from(level), steps) % 2.0, 0.0, "{level} {steps}");
            }
        }
    }

    #[test]
    fn arrow_keys_change_only_the_primary_display() {
        const PANEL: (bool, bool) = (false, true);
        const EXTERNAL: (bool, bool) = (false, false);
        const OS_PRIMARY_EXTERNAL: (bool, bool) = (true, false);
        const OS_PRIMARY_PANEL: (bool, bool) = (true, true);
        // Linux, macOS: the built-in panel, wherever it is in the list.
        assert_eq!(arrow_targets(&[PANEL, EXTERNAL, EXTERNAL], false), vec![0]);
        assert_eq!(arrow_targets(&[EXTERNAL, PANEL], false), vec![1]);
        // No panel: the first display.
        assert_eq!(arrow_targets(&[EXTERNAL, EXTERNAL], false), vec![0]);
        // Windows: the system's primary display, even when the laptop's
        // panel comes first.
        assert_eq!(arrow_targets(&[PANEL, OS_PRIMARY_EXTERNAL], false), vec![1]);
        assert_eq!(arrow_targets(&[OS_PRIMARY_PANEL, EXTERNAL], false), vec![0]);
        assert_eq!(arrow_targets(&[], false), Vec::<usize>::new());
        assert_eq!(arrow_targets(&[], true), Vec::<usize>::new());
        // Linked: all of them, as dragging the primary's slider does.
        assert_eq!(arrow_targets(&[PANEL, EXTERNAL, EXTERNAL], true), vec![0, 1, 2]);
        assert_eq!(arrow_targets(&[EXTERNAL, OS_PRIMARY_EXTERNAL], true), vec![0, 1]);
        assert_eq!(primary_display(&[EXTERNAL, OS_PRIMARY_EXTERNAL, PANEL]), Some(1));
    }

    #[test]
    fn darkest_level_only_with_extra_dimming() {
        assert!(darkest_level_enabled(&Settings { extra_dimming: true, ..Settings::default() }));
        assert!(!darkest_level_enabled(&Settings { extra_dimming: false, ..Settings::default() }));
        // Every offered level is what the left end of the slider dims to.
        for (_, floor) in DIM_FLOORS {
            assert_eq!(crate::levels::split(crate::levels::DIM_ZONE, floor, 0.0), (0.0, floor));
        }
    }

    #[test]
    fn labels() {
        if cfg!(not(windows)) {
            assert_eq!(help_label(), "Permissions info");
        }
        assert_eq!(level_text(10.0, 25.0), "10% · dimmed");
        assert_eq!(level_text(60.0, 25.0), "60%");
    }
}
