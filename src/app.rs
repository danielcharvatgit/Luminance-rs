//! Application lifetime, split over two threads:
//!
//!  * The **core thread** owns the [`Controller`]. On Linux it runs a
//!    `GApplication` on the GLib main loop, with the D-Bus service,
//!    single-instance handling and the hold that keeps the process alive
//!    while software dimming is active (Wayland dimming disappears together
//!    with the process). On Windows and macOS it runs the loop of
//!    [`crate::runtime`]; there the process ends with its window, which
//!    restores normal brightness.
//!  * The **main thread** shows the egui window whenever the core asks for it
//!    (winit wants its event loop on the main thread). Closing the window does
//!    not end the process while the core still has a reason to run.
//!
//! The window never touches the controller directly: it reads a [`Snapshot`]
//! that the core publishes after every change, and sends work back as
//! closures that run on the core's main context ([`Core::run`]).

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui;

use crate::controller::Controller;
use crate::hw::Issue;
use crate::settings::Settings;
use crate::ui;

/// Core thread -> main thread.
pub enum UiMsg {
    /// Show the window, or bring it to the front if it is open.
    Present,
    /// The application is ending: close the window and exit.
    Quit,
}

/// One display as the window shows it.
#[derive(Clone, Debug)]
pub struct DisplayView {
    pub name: String,
    pub kind: String,
    pub internal: bool,
    /// The operating system's primary display (Windows), see hw::Display.
    pub primary: bool,
    pub level: f64,
    /// Size of the software-dimming zone at the bottom of the slider.
    pub zone: f64,
    pub contrast: Option<f64>,
}

/// A copy of the controller state, published by the core thread.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub loading: bool,
    pub displays: Vec<DisplayView>,
    pub issues: Vec<Issue>,
    pub settings: Settings,
    /// Description of the software dimming backend, `None` if there is none.
    pub dimming: Option<String>,
    /// Whether the dimming method (gamma or overlay) can be chosen.
    pub technique_choice: bool,
}

impl Snapshot {
    fn of(ctrl: &Controller) -> Self {
        Self {
            loading: ctrl.is_loading(),
            displays: ctrl
                .displays()
                .into_iter()
                .map(|d| DisplayView {
                    zone: ctrl.dim_zone(&d.info),
                    kind: d.info.kind_label(),
                    name: d.info.name,
                    internal: d.info.internal,
                    primary: d.info.primary,
                    level: d.level,
                    contrast: d.info.contrast,
                })
                .collect(),
            issues: ctrl.issues(),
            settings: ctrl.settings(),
            dimming: ctrl.dimmer.available().then(|| ctrl.dimmer.description()),
            technique_choice: ctrl.dimmer.supports_technique_choice(),
        }
    }
}

/// State shared by both threads.
#[derive(Default)]
pub struct Shared {
    snapshot: Mutex<Snapshot>,
    /// The open window's context, to wake it up when something changed.
    egui: Mutex<Option<egui::Context>>,
    /// The user closed the permission banner (for the rest of the session).
    pub banner_dismissed: std::sync::atomic::AtomicBool,
}

impl Shared {
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Lets the window show a change before the core has confirmed it.
    pub fn update_snapshot(&self, f: impl FnOnce(&mut Snapshot)) {
        if let Ok(mut s) = self.snapshot.lock() {
            f(&mut s);
        }
    }

    pub fn set_egui(&self, ctx: Option<egui::Context>) {
        if let Ok(mut e) = self.egui.lock() {
            *e = ctx;
        }
    }

    fn publish(&self, snapshot: Snapshot) {
        if let Ok(mut s) = self.snapshot.lock() {
            *s = snapshot;
        }
        self.repaint();
    }

    fn repaint(&self) {
        if let Some(ctx) = self.egui.lock().ok().and_then(|e| e.clone()) {
            ctx.request_repaint();
        }
    }
}

#[cfg(target_os = "linux")]
use linux::{core_main, Core};
#[cfg(not(target_os = "linux"))]
use portable::{core_main, Core};

pub use core_handle::CoreHandle;

mod core_handle {
    use std::rc::Rc;

    use crate::controller::Controller;

    /// Handle for the main thread to run code on the core thread.
    #[derive(Clone)]
    pub struct CoreHandle(pub(super) super::Core);

    impl CoreHandle {
        /// Runs `f` on the core thread. Does nothing once the core has stopped.
        pub fn run<F: FnOnce(&Rc<Controller>) + Send + 'static>(&self, f: F) {
            self.0.run(f);
        }

        /// Ends the application (restoring normal brightness).
        pub fn quit(&self) {
            self.0.quit();
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use gio::prelude::*;

    use crate::config::APP_ID;
    use crate::controller::Event;
    use crate::dbus;

    struct CoreState {
        app: gio::Application,
        ctrl: Rc<Controller>,
        /// Held while the window is open, as GTK holds the application for its windows.
        window: RefCell<Option<gio::ApplicationHoldGuard>>,
    }

    thread_local! {
        /// Set on the core thread between `startup` and the end of the main loop.
        static CORE: RefCell<Option<Rc<CoreState>>> = const { RefCell::new(None) };
    }

    fn core_state() -> Option<Rc<CoreState>> {
        CORE.with(|c| c.borrow().clone())
    }

    #[derive(Clone)]
    pub struct Core {
        context: glib::MainContext,
    }

    impl Core {
        pub fn new() -> Self {
            Core { context: glib::MainContext::default() }
        }

        pub fn run<F: FnOnce(&Rc<Controller>) + Send + 'static>(&self, f: F) {
            self.context.invoke(move || {
                if let Some(state) = core_state() {
                    f(&state.ctrl);
                }
            });
        }

        pub fn quit(&self) {
            self.context.invoke(|| {
                if let Some(state) = core_state() {
                    state.app.quit();
                }
            });
        }

        /// The user closed the window.
        pub fn window_closed(&self) {
            self.context.invoke(|| {
                let Some(state) = core_state() else { return };
                state.window.borrow_mut().take();
                // Only with D-Bus does the app stay in the background (see core_main).
                if state.ctrl.any_dimmed() && state.app.dbus_connection().is_some() {
                    let n = gio::Notification::new("Luminance Rust keeps running");
                    n.set_body(Some(
                        "Software dimming stays active in the background. Open Luminance Rust again to change it, \
                         or choose Quit from its menu to restore normal brightness.",
                    ));
                    state.app.send_notification(Some("background"), &n);
                }
            });
        }
    }

    pub fn core_main(argv: Vec<String>, shared: Arc<Shared>, ui: Sender<UiMsg>) -> ExitCode {
        let app = gio::Application::builder().application_id(APP_ID).build();
        // Keeps the process alive while software dimming is active.
        let hold: Rc<RefCell<Option<gio::ApplicationHoldGuard>>> = Rc::new(RefCell::new(None));

        let service = dbus::Service::export(&app);

        let shared_ref = shared.clone();
        app.connect_startup(move |app| {
            let ctrl = Controller::new();
            service.attach(&ctrl);
            // When started by D-Bus activation (CLI, OSD extension), linger briefly.
            app.set_inactivity_timeout(10_000);

            let weak_app = app.downgrade();
            let weak_ctrl = Rc::downgrade(&ctrl);
            let hold = hold.clone();
            let shared = shared_ref.clone();
            ctrl.subscribe(move |event| {
                let (Some(app), Some(ctrl)) = (weak_app.upgrade(), weak_ctrl.upgrade()) else { return };
                shared.publish(Snapshot::of(&ctrl));
                if !matches!(event, Event::Level | Event::Loaded) {
                    return;
                }
                let dimmed = ctrl.any_dimmed();
                let mut hold = hold.borrow_mut();
                // Without a bus nothing could reach a windowless instance,
                // so it quits with its window and restores brightness.
                if dimmed && hold.is_none() && app.dbus_connection().is_some() {
                    *hold = Some(app.hold());
                } else if !dimmed && hold.is_some() {
                    *hold = None;
                }
            });

            shared_ref.publish(Snapshot::of(&ctrl));
            CORE.with(|c| {
                *c.borrow_mut() =
                    Some(Rc::new(CoreState { app: app.clone(), ctrl: ctrl.clone(), window: RefCell::new(None) }))
            });
            ctrl.refresh();
        });

        let shared_end = shared.clone();
        let ui_tx = ui.clone();
        app.connect_activate(move |_| {
            let Some(state) = core_state() else { return };
            let mut window = state.window.borrow_mut();
            if window.is_none() {
                *window = Some(state.app.hold());
            }
            let _ = ui_tx.send(UiMsg::Present);
            shared.repaint();
        });

        app.connect_shutdown(move |_| {
            if let Some(state) = CORE.with(|c| c.borrow_mut().take()) {
                state.window.borrow_mut().take();
                state.ctrl.shutdown();
                // Give the compositor a moment to process the reset before exit.
                thread::sleep(Duration::from_millis(50));
            }
        });

        let code = app.run_with_args(&argv);
        let _ = ui.send(UiMsg::Quit);
        // An open window only looks at its messages when it repaints.
        shared_end.repaint();
        ExitCode::from(code.get())
    }
}

#[cfg(not(target_os = "linux"))]
mod portable {
    use super::*;
    use crate::runtime;

    thread_local! {
        static CTRL: RefCell<Option<Rc<Controller>>> = const { RefCell::new(None) };
    }

    #[derive(Clone)]
    pub struct Core {
        handle: runtime::Handle,
    }

    impl Core {
        pub fn run<F: FnOnce(&Rc<Controller>) + Send + 'static>(&self, f: F) {
            self.handle.invoke(move || {
                if let Some(ctrl) = CTRL.with(|c| c.borrow().clone()) {
                    f(&ctrl);
                }
            });
        }

        pub fn quit(&self) {
            self.handle.invoke(runtime::quit);
        }

        /// Without a background service the application ends with its window.
        pub fn window_closed(&self) {
            self.quit();
        }
    }

    /// Creates the loop; `core_main` runs it on the core thread.
    pub fn new_core() -> (Core, runtime::Loop) {
        let (handle, lp) = runtime::new();
        (Core { handle }, lp)
    }

    pub fn core_main(lp: runtime::Loop, core: Core, shared: Arc<Shared>, ui: Sender<UiMsg>) -> ExitCode {
        let startup_shared = shared.clone();
        let startup_ui = ui.clone();
        core.handle.invoke(move || {
            let ctrl = Controller::new();
            let weak = Rc::downgrade(&ctrl);
            let shared = startup_shared.clone();
            ctrl.subscribe(move |_| {
                if let Some(ctrl) = weak.upgrade() {
                    shared.publish(Snapshot::of(&ctrl));
                }
            });
            startup_shared.publish(Snapshot::of(&ctrl));
            CTRL.with(|c| *c.borrow_mut() = Some(ctrl.clone()));
            ctrl.refresh();
            let _ = startup_ui.send(UiMsg::Present);
        });
        runtime::run(lp);
        if let Some(ctrl) = CTRL.with(|c| c.borrow_mut().take()) {
            ctrl.shutdown();
            // Give the system a moment to process the reset before exit.
            thread::sleep(Duration::from_millis(50));
        }
        let _ = ui.send(UiMsg::Quit);
        shared.repaint();
        ExitCode::SUCCESS
    }
}

/// macOS: one instance per user. A second start asks the first one, through
/// a Unix socket in the settings directory, to show its window.
#[cfg(target_os = "macos")]
mod single_instance {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::sync::mpsc::Sender;
    use std::sync::Arc;

    use super::{Shared, UiMsg};

    const ACTIVATE: &[u8] = b"activate\n";

    fn socket_path() -> PathBuf {
        crate::settings::config_dir().join("instance.sock")
    }

    /// True if another instance was found and asked to show itself.
    pub fn activate_running() -> bool {
        match UnixStream::connect(socket_path()) {
            Ok(mut s) => {
                let _ = s.write_all(ACTIVATE);
                true
            }
            Err(_) => false,
        }
    }

    /// Listens for later starts; each one brings the window to the front.
    pub fn listen(ui: Sender<UiMsg>, shared: Arc<Shared>) {
        let path = socket_path();
        let _ = std::fs::create_dir_all(crate::settings::config_dir());
        // A socket left by a crashed instance (connect failed above).
        let _ = std::fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else { return };
        let _ = std::thread::Builder::new().name("luminance-instance".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut buf = [0u8; 16];
                let mut stream = stream;
                if let Ok(n) = stream.read(&mut buf) {
                    if &buf[..n] == ACTIVATE {
                        let _ = ui.send(UiMsg::Present);
                        shared.repaint();
                    }
                }
            }
        });
    }

    pub fn release() {
        let _ = std::fs::remove_file(socket_path());
    }
}

/// Runs the window loop on the main thread until the core ends.
fn window_loop(core: &Core, shared: &Arc<Shared>, rx: &Receiver<UiMsg>) {
    let handle = CoreHandle(core.clone());
    // Waits for the core to ask for a window; ends when the core ends.
    while let Ok(msg) = rx.recv() {
        match msg {
            UiMsg::Present => match ui::run_window(&handle, shared, rx) {
                ui::Closed::ByUser => core.window_closed(),
                ui::Closed::ByCore => break,
            },
            UiMsg::Quit => break,
        }
    }
}

#[cfg(target_os = "linux")]
pub fn run(argv: Vec<String>) -> ExitCode {
    let shared = Arc::new(Shared::default());
    let (tx, rx): (Sender<UiMsg>, Receiver<UiMsg>) = mpsc::channel();
    let core_shared = shared.clone();
    let core_thread =
        match thread::Builder::new().name("luminance-core".into()).spawn(move || core_main(argv, core_shared, tx)) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("luminance: cannot start: {e}");
                return ExitCode::FAILURE;
            }
        };
    window_loop(&Core::new(), &shared, &rx);
    core_thread.join().unwrap_or(ExitCode::FAILURE)
}

#[cfg(not(target_os = "linux"))]
pub fn run(_argv: Vec<String>) -> ExitCode {
    // No D-Bus: a second start brings the running window to the front.
    #[cfg(windows)]
    if crate::win32::activate_running_instance(crate::config::APP_ID, crate::config::APP_NAME) {
        return ExitCode::SUCCESS;
    }
    #[cfg(target_os = "macos")]
    if single_instance::activate_running() {
        return ExitCode::SUCCESS;
    }

    let shared = Arc::new(Shared::default());
    let (tx, rx): (Sender<UiMsg>, Receiver<UiMsg>) = mpsc::channel();
    #[cfg(target_os = "macos")]
    single_instance::listen(tx.clone(), shared.clone());

    let (core, lp) = portable::new_core();
    let core_shared = shared.clone();
    let core2 = core.clone();
    let core_thread = match thread::Builder::new()
        .name("luminance-core".into())
        .spawn(move || core_main(lp, core2, core_shared, tx))
    {
        Ok(t) => t,
        Err(e) => {
            eprintln!("luminance: cannot start: {e}");
            return ExitCode::FAILURE;
        }
    };
    window_loop(&core, &shared, &rx);
    let code = core_thread.join().unwrap_or(ExitCode::FAILURE);
    #[cfg(target_os = "macos")]
    single_instance::release();
    code
}
