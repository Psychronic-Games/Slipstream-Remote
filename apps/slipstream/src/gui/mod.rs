//! The desktop GUI.

#[cfg(target_os = "android")]
mod android;
mod approval;
mod autostart;
mod chats;
#[cfg(target_os = "linux")]
mod desktop;
mod file_previews;
mod files;
#[cfg(any(windows, test))]
mod graphics;
mod home;
mod keys;
#[cfg(windows)]
mod lite;
#[cfg(target_os = "macos")]
mod macos_links;
mod manage;
mod meetings;
mod network;
mod pointer;
mod remote;
mod saved;
#[cfg(windows)]
mod scheme;
mod session_tabs;
mod session_windows;
#[cfg(windows)]
mod softgl;
mod support_report;
#[cfg(any(windows, test))]
mod support_status;
#[cfg(windows)]
pub use graphics::{ENV_PROBE as GRAPHICS_PROBE, probe as probe_graphics, start_failed as graphics_start_failed};
#[cfg(target_os = "linux")]
mod desktop_drop;
mod quick_connect;
mod relay;
#[cfg(target_os = "linux")]
mod screen_access;
mod settings;
mod single;
pub mod theme;
mod touch;
mod tray;
mod video;
mod window_shape;

use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use anyhow::Result;
use eframe::{
    egui::{self, Align2, Color32, Rect, Ui, UiBuilder, pos2, vec2},
    egui_wgpu,
};
use slipstream_core::{
    config::Store,
    directory::{DeviceId, DirectoryClient},
    provision::{StationConfig, StationLink},
};
use slipstream_session::{Client, ClientEvent, ClientOptions, DirStatus, ViewerEvent, ViewerSession};
use theme::{Corner, pal};
use tokio::sync::{mpsc as tmpsc, oneshot};

#[derive(Debug, Default)]
pub struct GuiOptions {
    pub test_pattern: bool,
    /// (ID, password) to connect to at startup.
    pub connect: Option<(String, String)>,
    /// Save a PNG of the window after N seconds, then exit.
    pub screenshot: Option<(std::path::PathBuf, f64)>,
    pub page: Option<String>,
    /// Start hidden in the tray.
    pub minimized: bool,
    #[cfg(windows)]
    pub service_chat: bool,
    /// Open the file transfer window when a session starts (testing).
    pub open_files: bool,
    /// Initial window size (testing, e.g. full-page screenshots).
    pub window_size: Option<[f32; 2]>,
    /// A `slipstream://link?…` URL the app was opened with.
    pub link: Option<String>,
    /// The Android activity the app runs in.
    #[cfg(target_os = "android")]
    pub android_app: Option<android_activity::AndroidApp>,
}

#[cfg(target_os = "android")]
pub use android::{editor_action, set_insets};
/// Android: a `slipstream://` link the activity was opened with.
#[cfg(target_os = "android")]
pub use single::inbox::deliver as open_link;

pub fn run(opts: GuiOptions) -> Result<()> {
    let store = Store::open_default()?;
    // Only one Slipstream per profile: a second launch just brings the
    // running one to the front.
    #[cfg(not(target_os = "android"))]
    let Some(instance) = single::Instance::acquire(store.dir(), opts.link.as_deref(), opts.minimized) else {
        tracing::info!("Slipstream is already running; showing its window");
        return Ok(());
    };
    #[cfg(target_os = "macos")]
    macos_links::install();
    #[cfg(target_os = "linux")]
    if let Err(e) = desktop::integrate() {
        tracing::debug!("desktop integration skipped: {e:#}");
    }
    #[cfg(target_os = "linux")]
    if let Err(e) = autostart::refresh_enabled() {
        tracing::warn!("could not refresh autostart: {e:#}");
    }
    #[cfg(windows)]
    if let Err(e) = scheme::register() {
        tracing::debug!("link handler not registered: {e:#}");
    }
    let rt = Arc::new(tokio::runtime::Builder::new_multi_thread().enable_all().build()?);
    // With the Windows service installed, it is this computer's host (one
    // host per computer, one ID): the app then only controls others, and
    // keeps the service running.
    #[cfg(windows)]
    let via_service = crate::service::installed();
    #[cfg(windows)]
    if via_service {
        crate::service::keep_running();
    }
    // Likewise with the Linux service (systemd keeps that one running).
    #[cfg(target_os = "linux")]
    let via_service = !opts.test_pattern && crate::service::installed();
    // While someone is signed in here, this desktop hosts in the
    // service's place (screen sharing, clipboard, sound): a helper of the
    // app's does it, so the app itself stays as it is.
    #[cfg(target_os = "linux")]
    if via_service && opts.screenshot.is_none() {
        crate::service::spawn_desktop_host(store.dir());
    }
    // The service starts the app hidden at every sign-in, for its tray
    // icon; this user turned that off.
    #[cfg(windows)]
    if via_service && opts.minimized && !opts.service_chat && store.load_settings().app.hide_tray_with_service {
        return Ok(());
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let via_service = false;
    // Android registers a persistent host identity too; capture still
    // requires an explicit MediaProjection grant on the phone.
    let accept_sessions = !via_service;
    let (client, events) = rt.block_on(Client::start(
        store,
        ClientOptions {
            test_pattern: opts.test_pattern,
            accept_sessions,
            public_station: (!opts.test_pattern).then(slipstream_core::config::ServerSettings::public_station),
            ..Default::default()
        },
    ))?;
    #[cfg(windows)]
    let sync_service = via_service
        && !opts.test_pattern
        && opts.screenshot.is_none()
        && !crate::service::update_in_progress()
        && crate::service::needs_app_update().unwrap_or(false);

    // Whatever the graphics drivers do (missing, too old, crashing), a
    // window comes up: see `graphics`. If nothing can draw the full one,
    // it's the compact native window: the computer can still be controlled.
    #[cfg(windows)]
    {
        use graphics::Renderer;
        let renderer =
            if std::env::var_os("SLIPSTREAM_LITE").is_some() { Renderer::Compact } else { graphics::pick(&rt) };
        match renderer {
            Renderer::Full => {}
            Renderer::Compact => {
                tracing::warn!("no usable graphics: using the compact window");
                graphics::report(if std::env::var_os("SLIPSTREAM_LITE").is_some() {
                    "Compact window (asked for)"
                } else {
                    "Compact window (no graphics driver could draw the full one)"
                });
                return lite::run(rt, client, events, instance, opts.screenshot, via_service, sync_service);
            }
            Renderer::Relaunch(exe) => {
                // The copy waits for this one to let go of the instance port.
                tracing::info!(exe = %exe.display(), "relaunching beside the software renderer");
                std::process::Command::new(&exe)
                    .args(std::env::args_os().skip(1))
                    .env("SLIPSTREAM_RESTARTED", "1")
                    .spawn()?;
                drop(instance);
                rt.block_on(client.shutdown());
                return Ok(());
            }
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(theme::transparent_window())
            .with_title("Slipstream Remote")
            .with_app_id("slipstream-remote") // must match the .desktop file name (Wayland icons)
            .with_inner_size(opts.window_size.unwrap_or([1080.0, 700.0]))
            .with_min_inner_size([720.0, 480.0])
            .with_icon(theme::icon(128))
            .with_drag_and_drop(true),
        // winit 0.30 has no native Wayland file-drop events. Keep capture
        // and input on the Wayland portal, but use Xwayland for our windows
        // when available so the desktop can deliver files and folders.
        #[cfg(target_os = "linux")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            if std::env::var_os("DISPLAY").is_some() {
                builder.with_x11();
            }
        })),
        renderer: eframe::Renderer::Wgpu,
        // Ctrl+C/X/V are handled in `raw_input_hook`, which can see files
        // on the clipboard (egui only knows text).
        clipboard_shortcuts: false,
        // Queue one frame, not two: a remote screen is all about latency
        // (this saves a refresh interval, ~17 ms at 60 Hz).
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            surface: eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY,
            wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew({
                // eframe fills in the display handle.
                let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
                setup.native_adapter_selector = Some(Arc::new(video::pick_adapter));
                // Only the graphics API that was tried and works: a broken
                // driver for another one is never loaded.
                #[cfg(windows)]
                if let Some(backends) = graphics::backends() {
                    setup.instance_descriptor.backends = backends;
                }
                setup
            }),
            ..Default::default()
        },
        #[cfg(target_os = "android")]
        android_app: opts.android_app.clone(),
        ..Default::default()
    };
    let rt2 = rt.clone();
    let client2 = client.clone();
    let ran = eframe::run_native(
        "Slipstream Remote",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            if let Some(e) = graphics::test_start_error() {
                return Err(e.into());
            }
            theme::install(&cc.egui_ctx);
            let settings = client2.settings();
            theme::set(&cc.egui_ctx, theme::resolve(&settings.app.theme, settings.server.station_theme.as_deref()));
            // SLIPSTREAM_TEST_ZOOM=2: a desktop window drawn like a phone's
            // (screenshots of the narrow layout).
            if let Some(zoom) = std::env::var("SLIPSTREAM_TEST_ZOOM").ok().and_then(|z| z.parse::<f32>().ok()) {
                cc.egui_ctx.set_zoom_factor(zoom);
            }
            #[cfg(target_os = "android")]
            if let Some(app) = &opts.android_app {
                android::install(app.clone(), &cc.egui_ctx);
            }
            let render_state = cc.wgpu_render_state.clone().ok_or("the wgpu renderer is required")?;
            let how = video::describe(&render_state.adapter.get_info());
            #[cfg(windows)]
            graphics::report(&how);
            #[cfg(not(windows))]
            slipstream_platform::machine::set_app_graphics(&how);
            video::install(&render_state);
            let mut app = App::new(cc.egui_ctx.clone(), rt2, client2, events, render_state);
            app.page = match opts.page.as_deref() {
                Some("links") => Page::Links,
                Some("meetings") => Page::Meetings,
                Some("relay") => Page::Relay,
                Some("config") => Page::Settings,
                Some("about") => Page::About,
                _ => Page::Home,
            };
            if let Some((id, pw)) = opts.connect {
                app.connect_id = id;
                app.connect_pw = pw;
                app.start_connect(&cc.egui_ctx);
            }
            app.screenshot = opts.screenshot;
            app.via_service = via_service;
            #[cfg(windows)]
            if opts.test_pattern {
                app.setup_at_start = None;
            }
            #[cfg(windows)]
            if sync_service {
                app.check_service_update(&cc.egui_ctx);
            }
            #[cfg(windows)]
            if via_service {
                app.service_chat = Some(crate::service_chat::Gui::start(&app.rt, cc.egui_ctx.clone()));
            }
            let wake = cc.egui_ctx.clone();
            #[cfg(not(target_os = "android"))]
            let requests = instance.listen(move || wake.request_repaint());
            #[cfg(target_os = "android")]
            let requests = single::inbox::open(move || wake.request_repaint());
            app.show_requests = Some(requests);
            #[cfg(target_os = "macos")]
            {
                let wake = cc.egui_ctx.clone();
                app.link_inbox = Some(single::inbox::open(move || wake.request_repaint()));
            }
            // Link to a station: as asked, or (no station yet) from where the
            // browser says this download came from.
            let link = opts.link.as_deref().and_then(StationLink::parse).map(|l| (l, true)).or_else(|| {
                app.client.settings().server.url.is_none().then(|| {
                    slipstream_core::provision::download_origins()
                        .iter()
                        .find_map(|u| StationLink::parse(u))
                        .map(|l| (l, false))
                })?
            });
            if let Some((link, asked)) = link {
                app.start_link(&cc.egui_ctx, link, asked, asked);
            }
            app.start_hidden = opts.minimized && app.tray.is_some();
            app.open_files = opts.open_files;
            if let Some(link) = opts.link.filter(|link| link.starts_with("slipstream://meeting")) {
                app.meetings.join_text = link;
                app.page = Page::Meetings;
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"));
    // The graphics chosen couldn't start the window after all: the app is
    // starting again with the next option.
    #[cfg(windows)]
    if let Err(e) = &ran
        && graphics::start_failed(&format!("{e:#}"))
    {
        rt.block_on(client.shutdown());
        return Ok(());
    }
    ran?;
    rt.block_on(client.shutdown());
    Ok(())
}

/// Narrower than this (a phone held upright), the console is the handheld
/// layout (sections in a row along the bottom) and pages stack their parts.
pub const NARROW: f32 = 600.0;

/// A section's label, page and colour (as the theme in use has it).
type NavEntry = (&'static str, Page, fn() -> Color32);

/// The console's sections: label, page, colour.
const NAV: [NavEntry; 6] = [
    ("Bridge", Page::Home, pal::PEACH),
    ("Links", Page::Links, pal::BLUE),
    ("Meetings", Page::Meetings, pal::GREEN),
    ("Relay", Page::Relay, pal::CYAN),
    ("Config", Page::Settings, pal::VIOLET),
    ("About", Page::About, pal::GOLD),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Links,
    Meetings,
    Relay,
    Settings,
    About,
    Remote(u64),
}

pub struct Toast {
    text: String,
    color: Color32,
    until: Instant,
}

type LinkReply = oneshot::Receiver<Result<StationConfig, String>>;
type ConnectResult = Result<(ViewerSession, tmpsc::UnboundedReceiver<ViewerEvent>), String>;
type SessionAction = (u64, remote::TabAction);
type SessionActionQueue = (mpsc::Sender<SessionAction>, mpsc::Receiver<SessionAction>);

pub struct Attempt {
    destination: Option<egui::ViewportId>,
    pub id: DeviceId,
    pub password: String,
    /// Found on this signed-in station (`None`: the app's own).
    pub via: slipstream_session::StationRef,
    pub progress: Arc<Mutex<String>>,
    pub rx: oneshot::Receiver<ConnectResult>,
    pub task: tokio::task::JoinHandle<()>,
}

/// An available app update and its installation progress.
pub struct UpdateState {
    pub info: slipstream_session::update::UpdateInfo,
    pub progress: Arc<Mutex<(u64, u64)>>,
    pub installing: bool,
    pub service_only: bool,
    pub error: Option<String>,
    rx: Option<oneshot::Receiver<Result<Option<std::path::PathBuf>, String>>>,
}

impl UpdateState {
    fn new(info: slipstream_session::update::UpdateInfo) -> Self {
        Self {
            info,
            progress: Arc::new(Mutex::new((0, 0))),
            installing: false,
            service_only: false,
            error: None,
            rx: None,
        }
    }
}

/// Chat with whoever is controlling this computer. Shared with its window,
/// which egui draws on that window's own schedule.
#[derive(Default)]
pub struct HostChat {
    pub log: Vec<(bool, String)>,
    pub input: String,
    pub open: bool,
    /// A message arrived: bring the chat window up.
    pub ping: bool,
    /// The window was put above the others for a message: it goes back to
    /// an ordinary window once the person there looks at it.
    pub raised: bool,
    pub status: String,
    pub status_open: bool,
}

/// A chat-only link asked for the screen. Links that do so straight away
/// (ordinary sessions) were already announced; a chat turning into one gets
/// its own notice.
fn host_session_viewing(incoming: &mut [IncomingSession], session: u64) -> Option<String> {
    let s = incoming.iter_mut().find(|s| s.id == session && s.chat_only)?;
    s.chat_only = false;
    (s.started.elapsed() > Duration::from_secs(2)).then(|| format!("{} can now see this screen", s.peer))
}

pub struct IncomingSession {
    pub id: u64,
    pub peer: String,
    pub chat: Arc<Mutex<HostChat>>,
    pub started: Instant,
    /// Chat only so far: the link hasn't asked for the screen, sound or
    /// control (see `ClientEvent::HostSessionViewing`).
    pub chat_only: bool,
}

pub struct App {
    pub rt: Arc<tokio::runtime::Runtime>,
    pub client: Client,
    render_state: egui_wgpu::RenderState,
    events: mpsc::Receiver<ClientEvent>,
    t0: Instant,
    pub page: Page,
    pub dir_status: DirStatus,
    pub public_status: DirStatus,
    pub selected_public: bool,
    pub station_draft: (String, String),
    pub primary_station: Option<String>,
    pub service_public_status: Option<DirStatus>,
    pub service_station: Option<String>,
    pub password: String,
    pub service_password: Option<String>,
    pub connect_id: String,
    pub connect_pw: String,
    pub attempt: Option<Attempt>,
    pub tabs: Vec<Arc<Mutex<remote::RemoteTab>>>,
    session_actions: SessionActionQueue,
    session_tabs: Arc<Mutex<session_tabs::Tabs>>,
    quick_connect: quick_connect::QuickConnect,
    meetings: meetings::Meetings,
    link_approval: approval::LinkApproval,
    next_window: u64,
    connect_destination: Option<egui::ViewportId>,
    pub incoming: Vec<IncomingSession>,
    toasts: Vec<Toast>,
    pub settings_form: settings::SettingsForm,
    /// The settings revision the theme was last chosen from.
    theme_revision: u64,
    #[cfg(target_os = "linux")]
    screen_access: screen_access::ScreenAccess,
    pub motd: Option<String>,
    /// Organisation running our station, shown in the frame.
    pub org: Option<String>,
    window_focused: bool,
    /// Drawing on the processor (Mesa's llvmpipe, a VM without graphics):
    /// every frame costs real CPU time, so animations run slowly. `None`
    /// until the first frame has looked.
    software: Option<bool>,
    screenshot: Option<(std::path::PathBuf, f64)>,
    pub tray: Option<tray::Tray>,
    tray_status: String,
    quitting: bool,
    start_hidden: bool,
    /// The window is hidden in the tray.
    hidden: bool,
    /// Another launch asked us to show the window (or to link).
    show_requests: Option<mpsc::Receiver<single::Request>>,
    /// macOS: links from Apple Events (see `macos_links`).
    #[cfg(target_os = "macos")]
    link_inbox: Option<mpsc::Receiver<single::Request>>,
    #[cfg(target_os = "macos")]
    links_installed: bool,
    /// Exchanging a setup code with a station: (asked by the user, result).
    /// A station link being exchanged: asked for by the person, and whether
    /// it came from outside the app (a web page, another program).
    link_job: Option<(bool, bool, LinkReply)>,
    /// An outside link that would switch stations, waiting for Switch.
    station_switch: Option<(String, StationConfig)>,
    /// The Windows or Linux service hosts this computer (see `crate::service`).
    pub via_service: bool,
    #[cfg(windows)]
    pub service_chat: Option<crate::service_chat::Gui>,
    /// Installing or removing the service: (restart afterwards, result).
    service_job: Option<ServiceJob>,
    /// Windows: the station asks its apps to finish setting up (install the
    /// service) when first opened. `Some(false)` until that has been tried
    /// this run, `Some(true)` while it runs; to the person at the computer
    /// it's the app's own setup, so its messages don't say "service".
    #[cfg(windows)]
    setup_at_start: Option<bool>,
    /// The Bridge/Config "connect to your station" form.
    pub link_station: String,
    /// Bridge: linking a Public-only app to an organisation's station.
    pub link_open: bool,
    /// Station sign-ins and saved devices.
    saved: saved::Saved,
    chats: chats::Chats,
    relay: relay::Relay,
    manage: manage::Manage,
    pub link_code: String,
    /// Asking for a recent link's password (Bridge → Recent links).
    pub recent_prompt: Option<home::RecentPrompt>,
    window_title: String,
    logo: Option<egui::TextureHandle>,
    pub update: Option<UpdateState>,
    update_check: Option<oneshot::Receiver<Result<Option<slipstream_session::update::UpdateInfo>, String>>>,
    service_update_check: bool,
    /// Showing the "keeps running in the tray" explanation.
    tray_hint: bool,
    open_files: bool,
}

impl App {
    fn new(
        ctx: egui::Context,
        rt: Arc<tokio::runtime::Runtime>,
        client: Client,
        mut events: tmpsc::UnboundedReceiver<ClientEvent>,
        render_state: egui_wgpu::RenderState,
    ) -> Self {
        // Forward client events to the UI thread and wake it up.
        let (tx, rx) = mpsc::channel();
        let wake = ctx.clone();
        rt.spawn(async move {
            while let Some(ev) = events.recv().await {
                if tx.send(ev).is_err() {
                    break;
                }
                wake.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::RequestPaintWhileHidden);
                wake.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
        let settings_form = settings::SettingsForm::from(&client.settings());
        #[cfg(target_os = "linux")]
        let screen_access = {
            let mut access = screen_access::ScreenAccess::default();
            // Not when the Linux service hosts: it needs no approval.
            if std::env::var_os("WAYLAND_DISPLAY").is_some()
                && client.settings().host.enabled
                && !crate::service::installed()
            {
                access.start(&rt, &client, &ctx, false);
            }
            access
        };
        let tray = tray::Tray::new(&rt, &ctx);
        let org = client.settings().server.org_name.clone();
        Self {
            password: client.one_time_password(),
            service_password: None,
            dir_status: client.dir_status(),
            public_status: client.public_dir_status(),
            selected_public: !client.has_custom_station() && client.public_dir_status() != DirStatus::NotConfigured,
            station_draft: Default::default(),
            primary_station: client
                .settings()
                .server
                .url
                .filter(|url| !slipstream_core::config::is_public_station(url)),
            service_public_status: None,
            service_station: None,
            rt,
            client,
            render_state,
            events: rx,
            t0: Instant::now(),
            page: Page::Home,
            connect_id: String::new(),
            connect_pw: String::new(),
            attempt: None,
            tabs: Vec::new(),
            session_actions: mpsc::channel(),
            session_tabs: Arc::new(Mutex::new(session_tabs::Tabs::default())),
            quick_connect: Default::default(),
            meetings: Default::default(),
            link_approval: Default::default(),
            next_window: 1,
            connect_destination: None,
            incoming: Vec::new(),
            toasts: Vec::new(),
            settings_form,
            theme_revision: u64::MAX,
            #[cfg(target_os = "linux")]
            screen_access,
            motd: None,
            org,
            window_focused: true,
            software: None,
            screenshot: None,
            tray,
            tray_status: String::new(),
            quitting: false,
            start_hidden: false,
            hidden: false,
            show_requests: None,
            #[cfg(target_os = "macos")]
            link_inbox: None,
            #[cfg(target_os = "macos")]
            links_installed: false,
            link_job: None,
            station_switch: None,
            via_service: false,
            #[cfg(windows)]
            service_chat: None,
            service_job: None,
            #[cfg(windows)]
            setup_at_start: Some(false),
            link_station: String::new(),
            link_open: false,
            saved: saved::Saved::default(),
            chats: chats::Chats::default(),
            relay: relay::Relay::default(),
            manage: manage::Manage::default(),
            link_code: String::new(),
            recent_prompt: None,
            logo: None,
            window_title: String::new(),
            update: None,
            update_check: None,
            service_update_check: false,
            tray_hint: false,
            open_files: false,
        }
    }

    fn set_visible(&mut self, ctx: &egui::Context, visible: bool) {
        self.hidden = !visible;
        if !visible {
            self.session_tabs.lock().unwrap().hide_target();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(visible));
    }

    /// How often to redraw for animations alone: the display's rate on a
    /// graphics card, a few times a second when the processor draws.
    pub fn frame_interval(&self) -> Duration {
        if self.software == Some(true) { Duration::from_millis(125) } else { Duration::from_millis(16) }
    }

    pub fn time(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    pub fn toast(&mut self, text: impl Into<String>, color: Color32) {
        self.toasts.push(Toast { text: text.into(), color, until: Instant::now() + Duration::from_secs(5) });
    }

    pub fn regenerate_password(&mut self) {
        #[cfg(windows)]
        if self.via_service {
            if let Some(bridge) = &self.service_chat {
                bridge.sender().regenerate_password();
            }
            return;
        }
        self.password = self.client.regenerate_password();
    }

    fn handle_events(&mut self) {
        #[cfg(windows)]
        if let Some(bridge) = &mut self.service_chat {
            use crate::service_chat::Event;
            while let Ok(event) = bridge.events.try_recv() {
                match event {
                    Event::Password(password) => self.service_password = password,
                    Event::Directories { primary, public, station } => {
                        self.service_station = station;
                        self.dir_status = primary.unwrap_or(DirStatus::Connecting);
                        self.service_public_status = public;
                    }
                    Event::MeetingCall(call) => self.meetings.incoming = call,
                    Event::LinkApproval(request) => self.link_approval.pending = request,
                    Event::Started { session, peer } => {
                        if !self.incoming.iter().any(|s| s.id == session) {
                            self.incoming.push(IncomingSession {
                                id: session,
                                peer,
                                chat: Default::default(),
                                started: Instant::now(),
                                chat_only: true,
                            });
                        }
                    }
                    Event::Viewing { session } => {
                        if let Some(note) = host_session_viewing(&mut self.incoming, session) {
                            self.toasts.push(Toast {
                                text: note,
                                color: pal::RED(),
                                until: Instant::now() + Duration::from_secs(5),
                            });
                        }
                    }
                    Event::Status { session, text } => {
                        if let Some(s) = self.incoming.iter().find(|s| s.id == session) {
                            let mut chat = s.chat.lock().unwrap();
                            chat.status_open = !text.is_empty();
                            chat.status = text;
                        }
                    }
                    Event::Ended { session } => self.incoming.retain(|s| s.id != session),
                    Event::Message { session, ours, text } => {
                        if let Some(session) = self.incoming.iter_mut().find(|s| s.id == session) {
                            let mut chat = session.chat.lock().expect("chat lock");
                            chat.log.push((ours, text));
                            if !ours {
                                chat.open = true;
                                chat.ping = true;
                            }
                        }
                    }
                }
            }
        }

        while let Ok(ev) = self.events.try_recv() {
            match ev {
                ClientEvent::Directory(s) => {
                    if self.client.has_custom_station() || self.client.public_dir_status() == DirStatus::NotConfigured {
                        self.dir_status = s;
                    }
                }
                ClientEvent::PublicDirectory(s) => {
                    self.public_status = s.clone();
                    if !self.client.has_custom_station() {
                        self.dir_status = s;
                    }
                }
                ClientEvent::Password(p) => self.password = p,
                ClientEvent::Motd(m) => self.motd = Some(m),
                ClientEvent::Org(o) => self.org = o,
                ClientEvent::HostSessionStarted { session, peer } => {
                    self.toast(format!("{peer} is now connected to this device"), pal::RED());
                    self.incoming.push(IncomingSession {
                        id: session,
                        peer,
                        chat: Default::default(),
                        started: Instant::now(),
                        chat_only: true,
                    });
                }
                ClientEvent::HostSessionViewing { session } => {
                    if let Some(note) = host_session_viewing(&mut self.incoming, session) {
                        self.toast(note, pal::RED());
                    }
                }
                ClientEvent::HostSessionEnded { session, reason } => {
                    if let Some(s) = self.incoming.iter().find(|s| s.id == session) {
                        let peer = s.peer.clone();
                        self.toast(format!("Link with {peer} closed: {reason}"), pal::LAVENDER());
                    }
                    self.incoming.retain(|s| s.id != session);
                }
                ClientEvent::HostChat { session, text } => {
                    if let Some(s) = self.incoming.iter_mut().find(|s| s.id == session) {
                        let mut chat = s.chat.lock().expect("chat lock");
                        chat.log.push((false, text));
                        chat.open = true;
                        chat.ping = true;
                    }
                }
                ClientEvent::HostStatus { session, text } => {
                    if let Some(s) = self.incoming.iter().find(|s| s.id == session) {
                        let mut chat = s.chat.lock().unwrap();
                        chat.status_open = !text.is_empty();
                        chat.status = text;
                    }
                }
                ClientEvent::FileReceived { path, .. } => {
                    self.toast(format!("Received {}", path.display()), pal::GREEN());
                }
                ClientEvent::Notice(n) => self.toast(n, pal::GOLD()),
                ClientEvent::CallChanged | ClientEvent::LinkApproval => {}
                ClientEvent::UpdateAvailable(info) => {
                    if self.update.as_ref().is_none_or(|u| !u.installing && u.info != info) {
                        self.update = Some(UpdateState::new(info));
                    }
                }
            }
        }
    }

    /// Starts connecting to `id` in the background.
    pub fn select_public(&mut self, public: bool) {
        if self.selected_public != public {
            std::mem::swap(&mut self.connect_id, &mut self.station_draft.0);
            std::mem::swap(&mut self.connect_pw, &mut self.station_draft.1);
            self.selected_public = public;
        }
    }

    pub fn service_station_matches(&self) -> bool {
        self.service_station.as_deref().is_none_or(|actual| {
            let norm = slipstream_core::directory::normalize_server_url;
            self.client
                .station_settings()
                .url
                .as_deref()
                .is_some_and(|expected| norm(expected).ok() == norm(actual).ok())
        })
    }

    pub fn selected_dir_status(&self) -> DirStatus {
        // The Linux service is the host: its registration is what counts,
        // not this app's own (which only looks others up).
        #[cfg(target_os = "linux")]
        if self.via_service {
            let public = self.selected_public || !self.client.has_custom_station();
            return match crate::service::hosted_id(public) {
                _ if !crate::service::is_running() => {
                    DirStatus::Error("The Slipstream service isn't running: see Config → Linux service".into())
                }
                Some(id) => DirStatus::Online { id },
                None => DirStatus::Connecting,
            };
        }
        if self.selected_public {
            if self.via_service {
                self.service_public_status.clone().unwrap_or(DirStatus::Connecting)
            } else {
                self.public_status.clone()
            }
        } else if self.via_service && !self.service_station_matches() {
            DirStatus::Error(
                "Apply the saved station settings to the Windows service: Config → Windows service → Apply settings"
                    .into(),
            )
        } else {
            self.dir_status.clone()
        }
    }

    pub fn start_connect(&mut self, ctx: &egui::Context) {
        let id: DeviceId = match self.connect_id.parse() {
            Ok(id) => id,
            Err(e) => {
                self.toast(format!("{e}"), pal::RED());
                return;
            }
        };
        if self.connect_pw.trim().is_empty() {
            self.toast("Enter the partner's password", pal::RED());
            return;
        }
        let password = self.connect_pw.clone();
        let station = if self.selected_public {
            slipstream_session::StationRef::Public
        } else {
            slipstream_session::StationRef::Primary
        };
        self.start_connect_at(ctx, id, password, station);
    }

    /// Connects to `id`, found on this app's station (`via: None`) or a
    /// signed-in one.
    pub fn start_connect_to(
        &mut self,
        ctx: &egui::Context,
        id: DeviceId,
        password: String,
        via: Option<slipstream_session::AccountRef>,
    ) {
        self.start_connect_at(ctx, id, password, via.map(slipstream_session::StationRef::Account).unwrap_or_default());
    }

    pub fn start_connect_at(
        &mut self,
        ctx: &egui::Context,
        id: DeviceId,
        password: String,
        via: slipstream_session::StationRef,
    ) {
        let via = if via == slipstream_session::StationRef::Primary
            && !self.client.has_custom_station()
            && self.client.public_dir_status() != DirStatus::NotConfigured
        {
            slipstream_session::StationRef::Public
        } else {
            via
        };
        // A refused request keeps the window it was meant for.
        if self.attempt.is_some() {
            return;
        }
        let destination = self.connect_destination.take();
        let progress = Arc::new(Mutex::new(format!("Locating {id}…")));
        let (tx, rx) = oneshot::channel();
        let client = self.client.clone();
        let p = progress.clone();
        let wake = ctx.clone();
        let (pw, station) = (password.clone(), via.clone());
        let task = self.rt.spawn(async move {
            let w2 = wake.clone();
            let progress = move |msg| {
                *p.lock().unwrap() = msg;
                w2.request_repaint();
            };
            let result = client.connect_on(&station, id, &pw, progress).await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(result);
            wake.request_repaint();
        });
        self.attempt = Some(Attempt { destination, id, password, via, progress, rx, task });
    }

    fn poll_attempt(&mut self, ctx: &egui::Context) {
        let Some(attempt) = &mut self.attempt else { return };
        let result = match attempt.rx.try_recv() {
            Ok(r) => r,
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(oneshot::error::TryRecvError::Closed) => Err("connection attempt failed".into()),
        };
        let attempt = self.attempt.take().expect("checked");
        saved::link_made(self, ctx, attempt.id, result.is_ok());
        match result {
            Ok((session, events)) => {
                self.open_link_tab(
                    ctx,
                    session,
                    events,
                    attempt.password,
                    attempt.via,
                    attempt.destination,
                    Vec::new(),
                );
                self.connect_pw.clear();
            }
            Err(e) => {
                tracing::warn!("link to {} failed: {e}", attempt.id);
                self.toast(format!("Link failed: {e}"), pal::RED());
                // A refused password for a saved device: ask again, offering
                // to replace a saved password that no longer works.
                if chats::wrong_password(&e)
                    && let slipstream_session::StationRef::Account(account) = &attempt.via
                {
                    let name = saved::device_name(self, account, attempt.id);
                    if !saved::prompt_open(self) {
                        saved::ask_password(
                            self,
                            account,
                            attempt.id,
                            &name,
                            saved::Purpose::Connect,
                            Some(saved::REFUSED.into()),
                        );
                        saved::set_prompt_destination(self, attempt.destination);
                    }
                }
            }
        }
    }

    /// Shows a newly established link as a session tab (or window), with
    /// any chat it had before it was a session.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn open_link_tab(
        &mut self,
        ctx: &egui::Context,
        session: ViewerSession,
        events: tmpsc::UnboundedReceiver<ViewerEvent>,
        password: String,
        via: slipstream_session::StationRef,
        destination: Option<egui::ViewportId>,
        chat: Vec<(bool, String)>,
    ) {
        let play_audio = self.client.settings().viewer.play_audio;
        // Phones start with the trackpad: fingers are too broad to click a
        // shrunken desktop where they land.
        let trackpad = remote::touch_ui();
        let mut link = remote::Link::new(session, events, password, play_audio, trackpad);
        link.via = via;
        link.local_name = self.client.settings().device_name;
        link.adopt_chat(chat);
        link.files.lock().unwrap().open = self.open_files;
        self.toast(format!("Link established with {}", link.info.host_name), pal::GREEN());
        let main = link.info.displays.iter().find(|d| d.primary).map(|d| d.index);
        let displays = link.wanted_displays();
        let link = Arc::new(Mutex::new(link));
        // A tab for each of its screens, the main one in front.
        let mut ids = Vec::new();
        for display in displays {
            let tab = remote::RemoteTab::for_screen(&link, display, ctx);
            ids.push((tab.id, display));
            self.tabs.push(Arc::new(Mutex::new(tab)));
        }
        let id = ids.iter().find(|(_, d)| Some(*d) == main).or(ids.first()).map(|(id, _)| *id).unwrap_or_default();
        self.page = Page::Remote(id);
        let destination = destination.or_else(|| {
            (self.client.settings().viewer.separate_windows && !ctx.embed_viewports()).then(|| {
                let viewport = egui::ViewportId::from_hash_of(("session-group", self.next_window));
                self.next_window += 1;
                viewport
            })
        });
        if let Some(destination) = destination {
            for (other, _) in ids.iter().filter(|(other, _)| *other != id) {
                self.move_session_tab(ctx, *other, destination, None);
            }
            self.move_session_tab(ctx, id, destination, None);
        }
        self.settings_form.refresh_recent(&self.client.settings());
    }

    /// Downloads and installs the pending update in the background.
    pub fn start_update(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if self.service_busy() {
            self.toast("Wait for the Windows service operation to finish before updating", pal::GOLD());
            return;
        }
        let Some(u) = &mut self.update else { return };
        if u.installing {
            return;
        }
        u.installing = true;
        u.error = None;
        let (tx, rx) = oneshot::channel();
        u.rx = Some(rx);
        let (client, info, progress, wake) = (self.client.clone(), u.info.clone(), u.progress.clone(), ctx.clone());
        #[cfg(windows)]
        let service_only = u.service_only;
        self.rt.spawn(async move {
            let w = wake.clone();
            #[cfg(windows)]
            if service_only {
                let r = crate::update::sync_service(&info).await.map(|()| None).map_err(|e| format!("{e:#}"));
                let _ = tx.send(r);
                wake.request_repaint();
                return;
            }
            let report = move |done, total| {
                *progress.lock().unwrap() = (done, total);
                w.request_repaint_after(Duration::from_millis(100));
            };
            // Android installs it itself: nothing to relaunch (`None`).
            #[cfg(target_os = "android")]
            let r = crate::update::install_android(&client, &info, report)
                .await
                .map(|()| None)
                .map_err(|e| format!("{e:#}"));
            #[cfg(not(target_os = "android"))]
            let r = crate::update::install(&client, &info, report).await.map(Some).map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
            wake.request_repaint();
        });
    }

    pub fn checking_update(&self) -> bool {
        self.update_check.is_some()
    }

    #[cfg(windows)]
    fn check_service_update(&mut self, ctx: &egui::Context) {
        self.service_update_check = true;
        let (tx, rx) = oneshot::channel();
        self.update_check = Some(rx);
        let (client, wake) = (self.client.clone(), ctx.clone());
        self.rt.spawn(async move {
            let _ = tx.send(client.available_update().await.map_err(|e| format!("{e:#}")));
            wake.request_repaint();
        });
    }

    /// Asks the station for an update right now (About page).
    pub fn check_update_now(&mut self, ctx: &egui::Context) {
        if self.update_check.is_some() || self.update.as_ref().is_some_and(|update| update.installing) {
            return;
        }
        let (client, wake) = (self.client.clone(), ctx.clone());
        let (tx, rx) = oneshot::channel();
        self.update_check = Some(rx);
        self.rt.spawn(async move {
            let _ = tx.send(client.check_update().await.map_err(|e| format!("{e:#}")));
            wake.request_repaint();
        });
    }

    /// Exchanges `link`'s setup code for its station's config, then switches
    /// to that station. `asked`: the user did this (a button, a typed code),
    /// so it replaces a server they typed in by hand and errors are shown.
    pub fn start_link(&mut self, ctx: &egui::Context, link: StationLink, asked: bool, external: bool) {
        let wake = ctx.clone();
        let (tx, rx) = oneshot::channel();
        self.link_job = Some((asked, external, rx));
        self.rt.spawn(async move {
            let r = async { DirectoryClient::new(&link.station, None)?.link(&link.code).await }.await;
            let _ = tx.send(r.map_err(|e| format!("{e:#}")));
            wake.request_repaint();
        });
    }

    pub fn linking(&self) -> bool {
        self.link_job.is_some()
    }

    /// Installs (or removes) the Windows service, through the administrator
    /// prompt; the app restarts afterwards so it hosts (or stops hosting).
    /// `start_first`: an installed, stopped service is just started if
    /// Windows lets this user, and reinstalled only if not.
    #[cfg(windows)]
    pub fn service_action(&mut self, ctx: &egui::Context, install: bool, start_first: bool) {
        if self.update.as_ref().is_some_and(|update| update.installing) {
            self.toast("Wait for the app update to finish before changing the service", pal::GOLD());
            return;
        }
        // The elevated process writes what went wrong here.
        let report = std::env::temp_dir().join(format!("slipstream-service-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&report);
        let args = if install {
            match Store::open_default() {
                Ok(store) => {
                    format!("service install --from \"{}\" --report \"{}\"", store.dir().display(), report.display())
                }
                Err(e) => return self.toast(format!("{e:#}"), pal::RED()),
            }
        } else {
            format!("service uninstall --report \"{}\"", report.display())
        };
        let (tx, rx) = oneshot::channel();
        // Adding or removing the service changes who hosts: restart then.
        let done = match (install, start_first) {
            (true, true) => "The service is running",
            (true, false) => "The service is installed and running",
            (false, _) => "The service was removed",
        };
        self.service_job = Some((install != self.via_service, done, rx));
        let wake = ctx.clone();
        crate::service::set_busy(true);
        std::thread::spawn(move || {
            if start_first {
                match crate::service::start() {
                    Ok(()) => {
                        crate::service::set_problem(None);
                        crate::service::set_busy(false);
                        let _ = tx.send(Ok(()));
                        wake.request_repaint();
                        return;
                    }
                    Err(e) => tracing::info!("starting the service directly: {e:#}; reinstalling it"),
                }
            }
            let result = match crate::service::run_elevated(&args) {
                // Installed: make sure it's running (the install starts it,
                // but check from here too, and start it if it isn't).
                Ok(0) if install && !crate::service::running() => crate::service::start().map_err(|e| format!("{e:#}")),
                Ok(0) => Ok(()),
                Ok(code) => Err(match std::fs::read_to_string(&report) {
                    Ok(why) if !why.trim().is_empty() => why.trim().to_string(),
                    _ => format!("that didn't work (code {code})"),
                }),
                Err(e) => Err(format!("{e:#}")),
            };
            let _ = std::fs::remove_file(&report);
            if let Err(e) = &result {
                tracing::warn!("service {}: {e}", if install { "install" } else { "removal" });
            }
            crate::service::set_problem(result.as_ref().err().cloned());
            crate::service::set_busy(false);
            let _ = tx.send(result);
            wake.request_repaint();
        });
    }

    /// The first time the app opens, if its station asks for it: installs
    /// the service through Windows' administrator prompt, once. The person
    /// at the computer sees only that prompt and "Setup finished"; Config
    /// keeps the service's own controls for technicians.
    #[cfg(windows)]
    fn setup_at_start(&mut self, ctx: &egui::Context) {
        if self.setup_at_start != Some(false) || self.service_job.is_some() || self.via_service {
            return;
        }
        let wanted = self
            .client
            .with_settings(|s| s.server.station_offers_setup && !s.app.setup_offered && s.server.url.is_some());
        if !wanted || crate::service::installed() {
            return;
        }
        // Once, whatever the answer: a "No" isn't asked again at every start.
        self.client.update_settings(|s| s.app.setup_offered = true);
        self.service_action(ctx, true, false);
        if self.service_job.is_some() {
            self.setup_at_start = Some(true);
            self.toast("Finishing setup: Windows will ask for permission", pal::BLUE());
        }
    }

    /// Installs (or removes) the Linux service, through the desktop's
    /// administrator prompt; the app restarts afterwards so it stops (or
    /// resumes) hosting. `start_first`: an installed, stopped service is
    /// just started.
    #[cfg(target_os = "linux")]
    pub fn service_action(&mut self, ctx: &egui::Context, install: bool, start_first: bool) {
        if self.update.as_ref().is_some_and(|update| update.installing) {
            self.toast("Wait for the app update to finish before changing the service", pal::GOLD());
            return;
        }
        if install && self.client.settings().host.permanent_password_secret.is_none() {
            self.toast(
                "Set and save an unattended password first: it is what lets you in at the login screen",
                pal::RED(),
            );
            return;
        }
        let store = match Store::open_default() {
            Ok(store) => store,
            Err(e) => return self.toast(format!("{e:#}"), pal::RED()),
        };
        // The elevated process writes what went wrong here.
        let report = store.dir().join("service-report.txt");
        let _ = std::fs::remove_file(&report);
        let mut args = vec!["service".to_string(), if install { "install" } else { "uninstall" }.to_string()];
        if install {
            args.extend(["--from".to_string(), store.dir().display().to_string()]);
        }
        args.extend(["--report".to_string(), report.display().to_string()]);
        let (tx, rx) = oneshot::channel();
        let done = match (install, start_first) {
            (true, true) => "The service is running",
            (true, false) => "The service is installed and running",
            (false, _) => "The service was removed",
        };
        // Adding or removing the service changes who hosts: restart then.
        self.service_job = Some((!start_first && install != self.via_service, done, rx));
        let wake = ctx.clone();
        crate::service::set_busy(true);
        std::thread::spawn(move || {
            let result = if start_first {
                crate::service::start().map_err(|e| format!("{e:#}"))
            } else {
                match crate::service::run_elevated(&args) {
                    Ok(0) => Ok(()),
                    Ok(code) => Err(match std::fs::read_to_string(&report) {
                        Ok(why) if !why.trim().is_empty() => why.trim().to_string(),
                        _ => format!("that didn't work (code {code})"),
                    }),
                    Err(e) => Err(format!("{e:#}")),
                }
            };
            let _ = std::fs::remove_file(&report);
            if let Err(e) = &result {
                tracing::warn!("service {}: {e}", if install { "install" } else { "removal" });
            }
            crate::service::set_problem(result.as_ref().err().cloned());
            crate::service::set_busy(false);
            let _ = tx.send(result);
            wake.request_repaint();
        });
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub fn service_busy(&self) -> bool {
        self.service_job.is_some()
    }

    fn poll_service(&mut self, ctx: &egui::Context) {
        let Some((restart, done, rx)) = &mut self.service_job else { return };
        let Ok(result) = rx.try_recv() else { return };
        let (restart, done) = (*restart, *done);
        self.service_job = None;
        #[cfg(windows)]
        let setup = self.setup_at_start == Some(true);
        #[cfg(windows)]
        if setup {
            self.setup_at_start = None;
        }
        #[cfg(not(windows))]
        let setup = false;
        match result {
            Err(_) if setup => {
                self.toast("Setup wasn't finished. You can finish it any time under Config.", pal::GOLD())
            }
            Ok(()) if !restart => self.toast(if setup { "Setup finished" } else { done }, pal::GREEN()),
            Ok(()) => {
                self.toast(
                    if setup { "Setup finished: restarting Slipstream" } else { "Done: restarting Slipstream" },
                    pal::GREEN(),
                );
                if let Ok(exe) = std::env::current_exe()
                    && std::process::Command::new(exe).env("SLIPSTREAM_RESTARTED", "1").spawn().is_ok()
                {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            // The details stay on the Config page (and the Bridge).
            Err(e) => self.toast(format!("The service: {}", e.lines().next().unwrap_or("")), pal::RED()),
        }
    }

    fn poll_link(&mut self) {
        let Some((asked, external, rx)) = &mut self.link_job else { return };
        let Ok(result) = rx.try_recv() else { return };
        let (asked, external) = (*asked, *external);
        self.link_job = None;
        match result {
            Ok(cfg) => {
                if slipstream_core::config::is_public_station(&cfg.server) && self.client.has_custom_station() {
                    if asked {
                        self.select_public(true);
                        self.toast("Slipstream Public is available on its tab", pal::GREEN());
                    }
                    return;
                }
                // A link from a web page or another program never moves this
                // computer to another organisation's station unasked.
                if external
                    && let Some(current) =
                        self.client.with_settings(|s| slipstream_core::provision::switch_needs_confirmation(s, &cfg))
                {
                    self.station_switch = Some((current, cfg));
                    return;
                }
                self.apply_station(cfg, asked);
            }
            Err(e) if asked => self.toast(format!("Couldn't connect to the station: {e}"), pal::RED()),
            Err(e) => tracing::info!("linking from the download address failed: {e}"),
        }
    }

    fn apply_station(&mut self, cfg: StationConfig, asked: bool) {
        self.client.update_settings(|s| {
            if asked {
                s.server.provisioned = true;
            }
            slipstream_core::provision::apply(s, &cfg);
        });
        self.settings_form = settings::SettingsForm::from(&self.client.settings());
        self.select_public(false);
        self.dir_status = self.client.dir_status();
        self.org = cfg.org.clone();
        self.link_code.clear();
        let name = cfg.org.unwrap_or_else(|| cfg.server.clone());
        self.toast(format!("Connected to {name}"), pal::GREEN());
    }

    /// Confirms a station switch asked for by an outside link.
    fn station_switch_window(&mut self, ctx: &egui::Context) {
        let Some((current, cfg)) = self.station_switch.clone() else { return };
        let (mut switch, mut keep) = (false, false);
        theme::modal("station-switch", pal::GOLD()).show(ctx, |ui| {
            ui.set_width(theme::dialog_width(ctx, 460.0));
            keep = theme::window_header(ui, "Switch station?", pal::GOLD()).close;
            let new = cfg.org.as_deref().map(|org| format!("{org} ({})", cfg.server)).unwrap_or_else(|| cfg.server.clone());
            ui.label(format!("A link asks this computer to move from {current} to {new}."));
            ui.label(egui::RichText::new("Support from your current provider stops reaching this computer. Only switch if your support provider sent you this link.").color(pal::DIM()));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                switch = theme::pill(ui, "Switch station", pal::GOLD()).clicked();
                keep |= theme::pill(ui, &format!("Keep {current}"), pal::BLUE()).clicked();
            });
        });
        if switch {
            self.station_switch = None;
            self.apply_station(cfg, true);
        } else if keep {
            self.station_switch = None;
        }
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &mut self.update_check
            && let Ok(r) = rx.try_recv()
        {
            self.update_check = None;
            let sync_service = std::mem::take(&mut self.service_update_check);
            match r {
                Ok(Some(info))
                    if sync_service
                        && info.version_key() < slipstream_session::update::UpdateInfo::current_version_key() =>
                {
                    self.toast("The station has an older package than this app; service catch-up needs matching signed release information", pal::RED());
                }
                Ok(Some(info)) => {
                    let catch_up = sync_service
                        && info.version_key() == slipstream_session::update::UpdateInfo::current_version_key();
                    if catch_up {
                        self.toast(
                            "Updating the Windows service from this app — Windows may request administrator approval",
                            pal::GREEN(),
                        );
                    } else {
                        self.toast(format!("Slipstream {} is available", info.label()), pal::GREEN());
                    }
                    self.update = Some(UpdateState::new(info));
                    if catch_up {
                        self.update.as_mut().unwrap().service_only = true;
                        self.start_update(ctx);
                    }
                }
                Ok(None) if sync_service => self.toast(
                    "The Windows service needs an update, but the station has no signed package available",
                    pal::RED(),
                ),
                Ok(None) => self.toast("Slipstream is up to date", pal::GREEN()),
                Err(e) => self.toast(format!("Update check failed: {e}"), pal::RED()),
            }
        }
        // What Android's installer said about an update handed to it.
        #[cfg(target_os = "android")]
        if let Some(message) = slipstream_platform::android::take_install_status()
            && !message.is_empty()
        {
            self.toast(message, pal::RED());
        }
        let Some(u) = &mut self.update else { return };
        let Some(rx) = &mut u.rx else { return };
        let Ok(result) = rx.try_recv() else { return };
        u.rx = None;
        u.installing = false;
        match result {
            #[cfg(target_os = "android")]
            Ok(None) => {
                self.update = None;
                self.toast("Android is installing the update: confirm when it asks", pal::GREEN());
            }
            #[cfg(not(target_os = "android"))]
            Ok(None) => {
                self.update = None;
                self.toast("The Windows service is up to date; this app stays open", pal::GREEN());
            }
            Ok(Some(exe)) => {
                // Relaunch the new version; it waits for us to exit first.
                let started = std::process::Command::new(&exe).env("SLIPSTREAM_RESTARTED", "1").spawn();
                match started {
                    Ok(_) => {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => u.error = Some(format!("Updated — please restart Slipstream ({e})")),
                }
            }
            Err(e) => u.error = Some(e),
        }
    }

    pub fn cancel_attempt(&mut self) {
        if let Some(a) = self.attempt.take() {
            a.task.abort();
        }
    }

    /// Ends the link the tab `id` shows a screen of, closing all its tabs.
    pub fn close_tab(&mut self, id: u64) {
        let Some(tab) = self.tab(id) else { return };
        let link = tab.lock().unwrap().link.clone();
        link.lock().unwrap().end_link();
        for other in self.link_tabs(&link) {
            self.drop_tab(other);
        }
    }

    /// The ids of a link's screen tabs, in strip order.
    pub(super) fn link_tabs(&self, link: &Arc<Mutex<remote::Link>>) -> Vec<u64> {
        self.tabs
            .iter()
            .filter_map(|t| {
                let t = t.lock().unwrap();
                t.same_link(link).then_some(t.id)
            })
            .collect()
    }

    /// A screen's tab closes; the link carries on with any others.
    fn close_screen(&mut self, id: u64) {
        let Some(tab) = self.tab(id) else { return };
        let (link, display) = {
            let t = tab.lock().unwrap();
            (t.link.clone(), t.display())
        };
        if self.link_tabs(&link).len() > 1 {
            link.lock().unwrap().hide_display(display);
            self.drop_tab(id);
        } else {
            self.close_tab(id);
        }
    }

    /// Keeps each link's screen tabs in step with its screens: ticked under
    /// Screens and plugged in. New ones join the window of the link's first
    /// tab, after its last.
    fn sync_screen_tabs(&mut self, ctx: &egui::Context, links: &[Arc<Mutex<remote::Link>>]) {
        for link in links {
            let wanted = link.lock().unwrap().wanted_displays();
            let present: Vec<(u64, u32, egui::ViewportId, usize)> = self
                .tabs
                .iter()
                .enumerate()
                .filter_map(|(i, t)| {
                    let t = t.lock().unwrap();
                    t.same_link(link).then(|| (t.id, t.display(), t.viewport_id(), i))
                })
                .collect();
            for (id, display, ..) in &present {
                if !wanted.contains(display) {
                    self.drop_tab(*id);
                }
            }
            let Some(&(_, _, viewport, _)) = present.first() else { continue };
            for display in wanted {
                if present.iter().any(|p| p.1 == display) {
                    continue;
                }
                let mut tab = remote::RemoteTab::for_screen(link, display, ctx);
                tab.detached = viewport != egui::ViewportId::ROOT;
                tab.window_group = tab.detached.then_some(viewport);
                tab.window_active = false;
                tab.update_window_repaint(ctx);
                // Beside its link's other screens, in display order.
                let after = self.tabs.iter().rposition(|t| {
                    let t = t.lock().unwrap();
                    t.same_link(link) && t.display() < display
                });
                let index = after.map(|i| i + 1).unwrap_or_else(|| {
                    self.tabs.iter().position(|t| t.lock().unwrap().same_link(link)).unwrap_or(self.tabs.len())
                });
                self.tabs.insert(index, Arc::new(Mutex::new(tab)));
                ctx.request_repaint_of(viewport);
            }
        }
    }

    /// Removes a tab without ending its link.
    fn drop_tab(&mut self, id: u64) {
        self.session_tabs.lock().unwrap().cancel(id);
        self.tabs.retain(|t| t.lock().unwrap().id != id);
        let alive: Vec<u64> = self.tabs.iter().map(|t| t.lock().unwrap().id).collect();
        video::retain_streams(&self.render_state, |s| s >= meetings::STREAM_BASE || alive.contains(&s));
        if self.page == Page::Remote(id) {
            self.page = self
                .tabs
                .iter()
                .find_map(|tab| {
                    let tab = tab.lock().unwrap();
                    (!tab.detached).then_some(Page::Remote(tab.id))
                })
                .unwrap_or(if self.tabs.is_empty() { Page::Home } else { Page::Links });
        }
    }

    fn tab(&self, id: u64) -> Option<Arc<Mutex<remote::RemoteTab>>> {
        self.tabs.iter().find(|t| t.lock().unwrap().id == id).cloned()
    }

    pub fn open_session_window(&mut self, ctx: &egui::Context, id: u64) {
        let existing = self.tab(id).and_then(|tab| {
            let tab = tab.lock().unwrap();
            tab.detached.then(|| tab.viewport_id())
        });
        if let Some(viewport) = existing {
            self.session_action(ctx, id, remote::TabAction::Activate);
            ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
            return;
        }
        self.detach_session_window(ctx, id);
    }

    fn detach_session_window(&mut self, ctx: &egui::Context, id: u64) {
        if ctx.embed_viewports() {
            self.page = Page::Remote(id);
            return;
        }
        let viewport = egui::ViewportId::from_hash_of(("session-group", self.next_window));
        self.next_window += 1;
        self.move_session_tab(ctx, id, viewport, None);
    }

    fn close_empty_session_window(&self, ctx: &egui::Context, viewport: egui::ViewportId) {
        if viewport != egui::ViewportId::ROOT && !self.tabs.iter().any(|t| t.lock().unwrap().viewport_id() == viewport)
        {
            ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Close);
        }
    }

    fn move_session_tab(&mut self, ctx: &egui::Context, id: u64, destination: egui::ViewportId, before: Option<u64>) {
        let Some(tab) = self.tab(id) else {
            return;
        };
        let old = tab.lock().unwrap().viewport_id();
        for other in &self.tabs {
            let mut other = other.lock().unwrap();
            other.release_keyboard();
            if other.viewport_id() == destination {
                other.window_active = false;
            }
        }
        {
            let mut tab = tab.lock().unwrap();
            tab.leave_fullscreen(ctx);
            tab.detached = destination != egui::ViewportId::ROOT;
            tab.window_group = tab.detached.then_some(destination);
            tab.window_active = true;
            tab.window_position = None;
            tab.update_window_repaint(ctx);
        }
        if let Some(index) = self.tabs.iter().position(|t| Arc::ptr_eq(t, &tab)) {
            let tab = self.tabs.remove(index);
            let index = before
                .and_then(|other| self.tabs.iter().position(|t| t.lock().unwrap().id == other))
                .unwrap_or(self.tabs.len());
            self.tabs.insert(index, tab);
        }
        if destination == egui::ViewportId::ROOT {
            self.page = Page::Remote(id);
            self.set_visible(ctx, true);
        } else if self.page == Page::Remote(id) {
            // Another screen of the same computer left in the console takes its place.
            let link = tab.lock().unwrap().link.clone();
            self.page = self
                .tabs
                .iter()
                .find_map(|t| {
                    let t = t.lock().unwrap();
                    (t.same_link(&link) && !t.detached).then_some(Page::Remote(t.id))
                })
                .unwrap_or(Page::Links);
        }
        self.close_empty_session_window(ctx, old);
        ctx.send_viewport_cmd_to(destination, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(destination, egui::ViewportCommand::Focus);
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }

    fn session_action(&mut self, ctx: &egui::Context, id: u64, action: remote::TabAction) {
        match action {
            remote::TabAction::None => {}
            remote::TabAction::NewLink(destination) => {
                self.quick_connect.destination = Some(destination);
                for tab in &self.tabs {
                    tab.lock().unwrap().release_keyboard();
                }
                self.quick_connect.open = true;
                self.quick_connect.focus = true;
                self.quick_connect.via = if self.selected_public {
                    slipstream_session::StationRef::Public
                } else {
                    slipstream_session::StationRef::Primary
                };
                self.set_visible(ctx, true);
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            }
            remote::TabAction::Bridge => {
                for tab in &self.tabs {
                    tab.lock().unwrap().release_keyboard();
                }
                self.page = Page::Home;
                self.set_visible(ctx, true);
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            }
            remote::TabAction::Meeting => {
                for tab in &self.tabs {
                    tab.lock().unwrap().release_keyboard();
                }
                self.page = Page::Meetings;
                self.set_visible(ctx, true);
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            }
            remote::TabAction::Close | remote::TabAction::CloseScreen => {
                let old = self.tab(id).map(|t| t.lock().unwrap().viewport_id());
                if matches!(action, remote::TabAction::Close) {
                    self.close_tab(id);
                } else {
                    self.close_screen(id);
                }
                if let Some(old) = old {
                    self.close_empty_session_window(ctx, old);
                }
            }
            remote::TabAction::Screen(display) => {
                let Some(tab) = self.tab(id) else { return };
                let link = tab.lock().unwrap().link.clone();
                let other = self.tabs.iter().find_map(|t| {
                    let t = t.lock().unwrap();
                    (t.same_link(&link) && t.display() == display).then(|| (t.id, t.viewport_id()))
                });
                if let Some((other, viewport)) = other {
                    self.session_action(ctx, other, remote::TabAction::Activate);
                    if viewport != egui::ViewportId::ROOT {
                        ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
                    }
                }
            }
            remote::TabAction::Detach => self.open_session_window(ctx, id),
            remote::TabAction::Activate => {
                for tab in &self.tabs {
                    tab.lock().unwrap().release_keyboard();
                }
                if let Some(tab) = self.tab(id) {
                    let viewport = tab.lock().unwrap().viewport_id();
                    if viewport != egui::ViewportId::ROOT {
                        for other in &self.tabs {
                            let mut other = other.lock().unwrap();
                            if other.viewport_id() == viewport {
                                other.window_active = other.id == id;
                            }
                        }
                        ctx.request_repaint_of(viewport);
                    } else {
                        self.page = Page::Remote(id);
                    }
                }
            }
            remote::TabAction::FloatAt(position) => {
                self.detach_session_window(ctx, id);
                if let Some(tab) = self.tab(id) {
                    tab.lock().unwrap().window_position = Some(position);
                }
                if let Some(tab) = self.tab(id) {
                    ctx.send_viewport_cmd_to(
                        tab.lock().unwrap().viewport_id(),
                        egui::ViewportCommand::OuterPosition(position),
                    );
                }
            }
            remote::TabAction::PlaceTab(destination, before) => self.move_session_tab(ctx, id, destination, before),
            remote::TabAction::Dock => self.move_session_tab(ctx, id, egui::ViewportId::ROOT, None),
        }
    }

    // ── Frame ──────────────────────────────────────────────────────────

    fn draw_frame(&mut self, ui: &mut Ui) -> Rect {
        let full = ui.max_rect();
        let t = self.time();
        let painter = ui.painter().clone();
        theme::backdrop(&painter, full, t);
        if full.width() < NARROW {
            return self.draw_frame_narrow(ui, full, t);
        }
        if !cfg!(target_os = "android") && (full.width() < 1000.0 || full.height() < 600.0) {
            return self.draw_frame_compact(ui, full);
        }

        let m = 10.0;
        let (l, top, r, b) = (full.left() + m, full.top() + m, full.right() - m, full.bottom() - m);
        let arm_w = 150.0;
        let bar_h = 26.0;
        let gap = 6.0;
        // Short windows (a phone on its side) get slimmer elbows, so the
        // section buttons still fit between them.
        let short = full.height() < 600.0;
        let elbow_w = ((r - l) * 0.34).max(arm_w + 120.0);
        let top_elbow = Rect::from_min_max(pos2(l, top), pos2(l + elbow_w, top + if short { 64.0 } else { 92.0 }));
        let bot_elbow = Rect::from_min_max(pos2(l, b - if short { 48.0 } else { 70.0 }), pos2(l + elbow_w, b));
        theme::elbow(&painter, top_elbow, arm_w, bar_h, Corner::TopLeft, pal::ORANGE());
        theme::elbow(&painter, bot_elbow, arm_w, bar_h, Corner::BottomLeft, pal::LAVENDER());

        // Elbow labels.
        painter.text(
            pos2(l + arm_w - 10.0, top_elbow.bottom() - 6.0),
            Align2::RIGHT_BOTTOM,
            theme::readout(7, t, 6),
            theme::mono(13.0),
            Color32::BLACK,
        );
        painter.text(
            pos2(l + arm_w - 10.0, bot_elbow.top() + 10.0),
            Align2::RIGHT_TOP,
            format!("v{}", slipstream_core::APP_VERSION),
            theme::mono(13.0),
            Color32::BLACK,
        );

        // Title, right-aligned on the top bar.
        let title = "SLIPSTREAM REMOTE";
        let title_galley = painter.layout_no_wrap(title.into(), theme::display_bold(38.0), pal::ORANGE());
        let title_w = title_galley.size().x;
        let title_pos = pos2(r - title_w, top + bar_h / 2.0 - title_galley.size().y / 2.0);
        painter.galley(title_pos, title_galley, pal::ORANGE());
        // The mark, just left of the title.
        let logo_size = 40.0;
        let logo_rect = Rect::from_min_size(pos2(title_pos.x - logo_size - 8.0, top - 2.0), vec2(logo_size, logo_size));
        let tex = self.logo_texture(ui.ctx());
        painter.image(tex, logo_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let title_pos = pos2(logo_rect.left(), title_pos.y);
        if let Some(org) = &self.org {
            painter.text(
                pos2(r, top + bar_h + 14.0),
                Align2::RIGHT_TOP,
                org.to_uppercase(),
                theme::display(17.0),
                pal::LAVENDER(),
            );
        }

        // Top bar segments between the elbow and the title.
        let seg_left = top_elbow.right() + gap;
        let seg_right = title_pos.x - 14.0;
        let segs = [(0.45, pal::PEACH()), (0.18, pal::VIOLET()), (0.37, pal::TAN())];
        bar_segments(&painter, seg_left, seg_right, top, bar_h, gap, &segs, t, true);

        // Bottom bar: segments and live status.
        let (status_text, status_color) = self.status_line();
        let status_galley = painter.layout_no_wrap(status_text, theme::display(18.0), status_color);
        let sw = status_galley.size().x;
        let bseg_left = bot_elbow.right() + gap;
        let status_x = r - sw;
        bar_segments(
            &painter,
            bseg_left,
            status_x - 14.0,
            b - bar_h,
            bar_h,
            gap,
            &[(0.25, pal::BLUE()), (0.5, pal::PERIWINKLE()), (0.25, pal::GOLD())],
            t,
            false,
        );
        painter.galley(pos2(status_x, b - bar_h / 2.0 - status_galley.size().y / 2.0), status_galley, status_color);

        // Sidebar navigation between the elbows.
        let nav_top = top_elbow.bottom() + gap;
        let nav_bottom = bot_elbow.top() - gap;
        let item_h = if short { 44.0 } else { 54.0 };
        let mut y = nav_top;
        for i in 0..NAV.len() {
            if y + item_h > nav_bottom {
                break;
            }
            self.nav_button(ui, i, Rect::from_min_size(pos2(l, y), vec2(arm_w, item_h)), false);
            y += item_h + gap;
        }
        // Filler block with ticking readouts.
        if nav_bottom - y > 20.0 {
            let filler = Rect::from_min_max(pos2(l, y), pos2(l + arm_w, nav_bottom));
            painter.rect_filled(filler, 2.0, pal::ORANGE().gamma_multiply(0.85));
            let mut ry = filler.top() + 8.0;
            let mut i = 0;
            while ry + 16.0 < filler.bottom() {
                painter.text(
                    pos2(filler.right() - 10.0, ry),
                    Align2::RIGHT_TOP,
                    theme::readout(100 + i, t, 7),
                    theme::mono(12.0),
                    Color32::BLACK.gamma_multiply(0.7),
                );
                ry += 18.0;
                i += 1;
            }
        }

        // Content area: inside the frame (below the organisation name, if shown).
        let content_top = top + bar_h + if self.org.is_some() { 44.0 } else { 22.0 };
        Rect::from_min_max(pos2(l + arm_w + 22.0, content_top), pos2(r, b - bar_h - 16.0))
    }

    /// A smaller console frame for short or narrow desktop windows.
    fn draw_frame_compact(&mut self, ui: &mut Ui, full: Rect) -> Rect {
        let frame = full.shrink(5.0);
        let p = ui.painter().clone();
        let top = frame.with_max_y(frame.top() + 31.0);
        p.rect_filled(top, 10.0, pal::PANEL());
        p.rect_filled(top.with_max_x(top.left() + 12.0), 6.0, pal::ORANGE());
        p.text(
            top.left_center() + vec2(21.0, 0.0),
            Align2::LEFT_CENTER,
            "SLIPSTREAM",
            theme::display_bold(17.0),
            pal::ORANGE(),
        );
        let start = top.left() + 128.0;
        let width = (top.right() - start - 3.0 * 4.0) / NAV.len() as f32;
        for (i, (label, page, color)) in NAV.iter().enumerate() {
            let color = &color();
            let rect = Rect::from_min_size(pos2(start + i as f32 * (width + 4.0), top.top()), vec2(width, 31.0));
            let active = self.page == *page || (*page == Page::Links && matches!(self.page, Page::Remote(_)));
            let response = ui.interact(rect, ui.scope_id().with(("compact-nav", i)), egui::Sense::click());
            p.rect_filled(rect, 8.0, if active || response.hovered() { *color } else { color.gamma_multiply(0.6) });
            let label = if *page == Page::Links && !self.tabs.is_empty() {
                format!("{label} · {}", self.tabs.len())
            } else {
                label.to_string()
            };
            p.text(rect.center(), Align2::CENTER_CENTER, label, theme::display(17.0), pal::BG());
            if response.clicked() {
                self.navigate(*page);
            }
        }
        let footer = frame.with_min_y(frame.bottom() - 21.0);
        p.rect_filled(footer, 6.0, pal::PANEL());
        p.rect_filled(footer.with_max_x(footer.left() + 45.0), 6.0, pal::LAVENDER());
        let (text, color) = self.status_line();
        p.with_clip_rect(footer.shrink(4.0)).text(
            footer.right_center() - vec2(6.0, 0.0),
            Align2::RIGHT_CENTER,
            text,
            theme::display(14.0),
            color,
        );
        Rect::from_min_max(pos2(frame.left() + 3.0, top.bottom() + 7.0), pos2(frame.right() - 3.0, footer.top() - 6.0))
    }

    fn navigate(&mut self, page: Page) {
        let single = self.tabs.first().filter(|_| self.tabs.len() == 1).and_then(|tab| {
            let tab = tab.lock().unwrap();
            (!tab.detached).then_some(tab.id)
        });
        self.page = if page == Page::Links { single.map(Page::Remote).unwrap_or(page) } else { page };
    }

    /// Section button `i` of [`NAV`]; `up`: in a row below the content.
    fn nav_button(&mut self, ui: &mut Ui, i: usize, rect: Rect, up: bool) {
        let (label, page, color) = NAV[i];
        let color = color();
        let active = self.page == page || (page == Page::Links && matches!(self.page, Page::Remote(_)));
        let mut text = label.to_string();
        if page == Page::Links && !self.tabs.is_empty() {
            text = format!("{label} · {}", self.tabs.len());
        }
        if theme::block_button_pointing(ui, rect, &text, &format!("{:02}-{}", i + 1, 40 + i * 13), color, active, up)
            .clicked()
        {
            self.navigate(page);
        }
    }

    /// The frame on a phone held upright, laid out like a handheld
    /// scanner: the title and a sensor sweep at the top, the sections as a
    /// row of buttons at the bottom (within reach of a thumb), the status
    /// along the bottom edge.
    fn draw_frame_narrow(&mut self, ui: &mut Ui, full: Rect, t: f64) -> Rect {
        let painter = ui.painter().clone();
        let m = 8.0;
        let (l, top, r, b) = (full.left() + m, full.top() + m, full.right() - m, full.bottom() - m);
        let (arm_w, bar_h, gap) = (48.0, 22.0, 5.0);

        // Header: an elbow, the title on its bar, a sweep and the
        // organisation under it.
        let elbow = Rect::from_min_max(pos2(l, top), pos2(l + arm_w + 36.0, top + 58.0));
        theme::elbow(&painter, elbow, arm_w, bar_h, Corner::TopLeft, pal::ORANGE());
        let title = painter.layout_no_wrap("SLIPSTREAM REMOTE".into(), theme::display_bold(26.0), pal::ORANGE());
        let title_pos = pos2(r - title.size().x, top + bar_h / 2.0 - title.size().y / 2.0);
        let logo = Rect::from_min_size(pos2(title_pos.x - 30.0, top - 2.0), vec2(26.0, 26.0));
        painter.galley(title_pos, title, pal::ORANGE());
        let tex = self.logo_texture(ui.ctx());
        painter.image(tex, logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        bar_segments(
            &painter,
            elbow.right() + gap,
            logo.left() - 8.0,
            top,
            bar_h,
            gap,
            &[(0.6, pal::PEACH()), (0.4, pal::TAN())],
            t,
            true,
        );
        let band = Rect::from_min_max(pos2(l + arm_w + 10.0, top + bar_h + 8.0), pos2(r, elbow.bottom()));
        let mut sweep_right = band.right();
        if let Some(org) = &self.org {
            let g = painter.layout_no_wrap(org.to_uppercase(), theme::display(15.0), pal::LAVENDER());
            sweep_right -= g.size().x + 10.0;
            painter.galley(pos2(r - g.size().x, band.center().y - g.size().y / 2.0), g, pal::LAVENDER());
        }
        if sweep_right - band.left() > 40.0 {
            theme::sweep(&painter, Rect::from_min_max(band.min, pos2(sweep_right, band.bottom())), t, pal::CYAN());
        }

        // Footer: the status bar, and the section buttons above it.
        let (status_text, status_color) = self.status_line();
        let status = painter.layout_no_wrap(status_text, theme::display(15.0), status_color);
        let status_x = r - status.size().x;
        bar_segments(
            &painter,
            l,
            status_x - 10.0,
            b - bar_h,
            bar_h,
            gap,
            &[(0.3, pal::LAVENDER()), (0.4, pal::BLUE()), (0.3, pal::GOLD())],
            t,
            false,
        );
        painter.galley(pos2(status_x, b - bar_h / 2.0 - status.size().y / 2.0), status, status_color);
        let pad_h = 52.0;
        let pad_y = b - bar_h - gap - pad_h;
        let w = (r - l - gap * (NAV.len() - 1) as f32) / NAV.len() as f32;
        for i in 0..NAV.len() {
            self.nav_button(ui, i, Rect::from_min_size(pos2(l + i as f32 * (w + gap), pad_y), vec2(w, pad_h)), true);
        }

        Rect::from_min_max(pos2(l + 2.0, elbow.bottom() + 12.0), pos2(r, pad_y - 20.0))
    }

    /// The Slipstream mark as a texture (rendered once).
    pub fn logo_texture(&mut self, ctx: &egui::Context) -> egui::TextureId {
        self.logo
            .get_or_insert_with(|| {
                let img = theme::render_logo(128, false);
                let color = egui::ColorImage::from_rgba_unmultiplied([128, 128], &img.rgba);
                ctx.load_texture("slipstream-logo", color, egui::TextureOptions::LINEAR)
            })
            .id()
    }

    fn status_line(&self) -> (String, Color32) {
        let incoming =
            if self.incoming.is_empty() { String::new() } else { format!("  ·  {} INBOUND", self.incoming.len()) };
        match &self.selected_dir_status() {
            DirStatus::Online { id } => (format!("STATION ONLINE  ·  ID {id}{incoming}"), pal::GREEN()),
            DirStatus::Connecting => ("CONTACTING RELAY NETWORK…".into(), pal::GOLD()),
            DirStatus::Ready => ("SERVER LINK READY".into(), pal::GREEN()),
            DirStatus::NotConfigured => ("NO SERVER CONFIGURED".into(), pal::RED()),
            DirStatus::Error(_) => (format!("SERVER CONNECTION FAILED{incoming}"), pal::RED()),
        }
    }

    fn draw_toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.until > Instant::now());
        if self.toasts.is_empty() {
            return;
        }
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 60.0;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toasts")));
        for toast in self.toasts.iter().rev().take(4) {
            let galley = painter.layout(toast.text.clone(), theme::body(16.0), pal::TEXT(), 520.0);
            let size = galley.size() + vec2(48.0, 18.0);
            let rect = Rect::from_min_size(pos2(screen.right() - size.x - 24.0, y - size.y), size);
            theme::glow(&painter, rect, 8.0, toast.color, 1.0);
            painter.rect_filled(rect, 8.0, pal::PANEL());
            painter.rect_filled(
                Rect::from_min_size(rect.min, vec2(10.0, rect.height())),
                egui::CornerRadius { nw: 8, sw: 8, ..Default::default() },
                toast.color,
            );
            painter.galley(rect.min + vec2(26.0, 9.0), galley, pal::TEXT());
            y -= size.y + 10.0;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn draw_tray_hint(&mut self, ctx: &egui::Context) {
        if !self.tray_hint {
            return;
        }
        let (mut hide, mut quit) = (false, false);
        let mut close = false;
        let result=theme::modal("tray-hint",pal::LAVENDER()).show(ctx, |ui| {
            ui.set_width(theme::dialog_width(ctx,460.0));
            let chrome=theme::window_header(ui,"Keep running in the tray?",pal::LAVENDER());
            close=chrome.close;
            ui.add_space(8.0);
            ui.label("Slipstream is set to keep running in the system tray when its window is closed, so this computer stays reachable. Use the tray icon to open it again or to quit.");
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                hide = theme::pill(ui, "Hide to tray", pal::LAVENDER()).clicked();
                quit = theme::pill(ui, "Quit Slipstream", pal::RED()).clicked();
            });
            chrome.footer(ui);
        });
        if close || result.should_close() {
            self.tray_hint = false;
        }
        if hide || quit {
            self.tray_hint = false;
            self.client.update_settings(|s| s.app.tray_hint_shown = true);
        }
        if hide {
            self.set_visible(ctx, false);
        }
        if quit {
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn draw_attempt_overlay(&mut self, ctx: &egui::Context) {
        let Some(a) = &self.attempt else { return };
        let progress = a.progress.lock().unwrap().clone();
        let id = a.id;
        let t = self.time();
        let mut cancel = false;
        let result = theme::modal("connecting", pal::BLUE()).show(ctx, |ui| {
            ui.set_width(theme::dialog_width(ctx, 420.0));
            let chrome = theme::window_header(ui, "Establishing link", pal::BLUE());
            cancel = chrome.close;
            ui.label(egui::RichText::new(format!("PARTNER {id}")).font(theme::mono(15.0)).color(pal::BLUE()));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), egui::Sense::hover());
                theme::spinner(ui.painter(), rect.center(), 14.0, pal::CYAN(), t);
                ui.add(egui::Label::new(egui::RichText::new(progress).font(theme::body(18.0))).wrap());
            });
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 36.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if theme::pill(ui, "Abort", pal::RED()).clicked() {
                        cancel = true;
                    }
                },
            );
            chrome.footer(ui);
        });
        // Escape, Close or Abort. Not any click beside the dialog (egui's
        // modal closes on those): the backdrop covers this window's own
        // title bar, and minimizing it while a slow link connected
        // silently gave up.
        if cancel || (result.should_close() && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.cancel_attempt();
        }
        ctx.request_repaint_after(self.frame_interval().max(Duration::from_millis(33)));
    }
}

impl App {
    fn maybe_screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, delay)) = &self.screenshot else { return };
        if self.time() < *delay {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let path = path.clone();
        self.screenshot = None;
        let exit = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            if let Err(e) = save_png(&path, &img) {
                eprintln!("screenshot failed: {e}");
            } else {
                eprintln!("screenshot saved to {}", path.display());
            }
            exit.send_viewport_cmd(egui::ViewportCommand::Close);
        })));
    }
}

/// Whether this `logic` call is part of an egui pass: eframe runs one while
/// any of the app's windows can be seen (the main one or one of its own),
/// and otherwise only ticks `logic`.
fn logic_draws(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.raw.viewports.is_empty() || i.raw.viewports.values().any(|v| v.visible() != Some(false)))
}

/// "Slipstream Remote - Acme IT" (matches the station's download names).
fn window_title(org: Option<&str>) -> String {
    match org.map(str::trim).filter(|o| !o.is_empty() && !o.eq_ignore_ascii_case("Slipstream Remote")) {
        Some(o) => format!("Slipstream Remote - {o}"),
        None => "Slipstream Remote".into(),
    }
}

/// Writes the app icon as PNG, or as a multi-size Windows `.ico` if the
/// path ends in `.ico`.
pub fn export_icon(path: &std::path::Path, size: u32) -> Result<()> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ico")) {
        return std::fs::write(path, ico_bytes(&[16, 24, 32, 48, 64, 128, 256])?).map_err(Into::into);
    }
    let icon = theme::icon(size);
    let img = egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &icon.rgba);
    save_png(path, &img)
}

/// An .ico with PNG-compressed images (supported since Windows Vista).
fn ico_bytes(sizes: &[u32]) -> Result<Vec<u8>> {
    let pngs: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let icon = theme::icon(s);
            let mut buf = Vec::new();
            let mut enc = png::Encoder::new(&mut buf, s, s);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&icon.rgba)?;
            Ok(buf)
        })
        .collect::<Result<_>>()?;
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&s, png) in sizes.iter().zip(&pngs) {
        let dim = if s >= 256 { 0 } else { s as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in pngs {
        out.extend_from_slice(&png);
    }
    Ok(out)
}

fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, img.size[0] as u32, img.size[1] as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    w.write_image_data(&bytes)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn bar_segments(
    painter: &egui::Painter,
    left: f32,
    right: f32,
    top: f32,
    h: f32,
    gap: f32,
    segs: &[(f32, Color32)],
    t: f64,
    pulse: bool,
) {
    let width = right - left - gap * (segs.len() as f32 - 1.0);
    if width < 40.0 {
        return;
    }
    let packet = pulse.then(|| {
        let px = left + ((t * 0.18).fract() as f32) * (right - left);
        Rect::from_center_size(pos2(px, top + h / 2.0), vec2(28.0, h))
    });
    let mut x = left;
    for (i, (frac, color)) in segs.iter().enumerate() {
        let w = width * frac;
        let rect = Rect::from_min_size(pos2(x, top), vec2(w, h));
        let last = i == segs.len() - 1;
        let cr = if last {
            egui::CornerRadius { ne: (h / 2.0) as u8, se: (h / 2.0) as u8, ..Default::default() }
        } else {
            egui::CornerRadius::ZERO
        };
        painter.rect_filled(rect, cr, *color);
        if let Some(packet) = packet {
            // Clip a copy of the actual segment, including its rounded cap.
            // Painting the packet itself leaks square corners past the cap.
            painter.with_clip_rect(packet.intersect(painter.clip_rect())).rect_filled(
                rect,
                cr,
                Color32::WHITE.gamma_multiply(0.25),
            );
        }
        x += w + gap;
    }
}

impl App {
    fn update_tray(&mut self) {
        let Some(tray) = &self.tray else { return };
        let status = match (&self.selected_dir_status(), self.incoming.len()) {
            (_, n) if n > 0 => format!("{n} remote session(s) active"),
            (DirStatus::Online { id }, _) => format!("Online · ID {id}"),
            (DirStatus::Connecting, _) => "Connecting…".into(),
            (DirStatus::Ready, _) => "Server reachable".into(),
            (DirStatus::NotConfigured, _) => "No server configured".into(),
            (DirStatus::Error(_), _) => "Server connection failed".into(),
        };
        if status != self.tray_status {
            tray.set_status(&self.rt, status.clone());
            self.tray_status = status;
        }
    }
}

/// A service install, start or removal under way: (restart afterwards,
/// what to say when it worked, the result).
type ServiceJob = (bool, &'static str, oneshot::Receiver<Result<(), String>>);

/// Resolve focus to one session; tool repaints never steal its input.
fn route_session_input(
    tabs: &[Arc<Mutex<remote::RemoteTab>>],
    page: Page,
    viewport: egui::ViewportId,
    focused: bool,
) -> Option<Arc<Mutex<remote::RemoteTab>>> {
    let target = tabs
        .iter()
        .find(|tab| {
            let tab = tab.lock().unwrap();
            tab.viewport_id() == viewport
                && ((tab.detached && tab.window_active) || (!tab.detached && page == Page::Remote(tab.id)))
        })
        .cloned();
    // The keyboard belongs to the link: its other screens' tabs keep it.
    let target_link = target.as_ref().map(|t| t.lock().unwrap().link.clone());
    for tab in tabs {
        let is_target = target.as_ref().is_some_and(|target| Arc::ptr_eq(tab, target));
        let mut tab = tab.lock().unwrap();
        let same_link = target_link.as_ref().is_some_and(|link| tab.same_link(link));
        if (focused && !same_link) || (!focused && is_target) {
            tab.release_keyboard();
        }
    }
    target
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(target_os = "linux")]
        self.screen_access.poll();
        // Here, not in `ui`: eframe skips that while the window is minimized,
        // and a link made meanwhile (a slow one, say) never opened.
        // The theme follows the settings: the app's own choice, else its
        // station's (which arrives with the station's hello).
        let revision = self.client.settings_revision();
        if revision != self.theme_revision {
            self.theme_revision = revision;
            let settings = self.client.settings();
            theme::set(ctx, theme::resolve(&settings.app.theme, settings.server.station_theme.as_deref()));
        }
        self.poll_attempt(ctx);
        self.poll_update(ctx);
        self.poll_link();
        self.poll_service(ctx);
        #[cfg(windows)]
        self.setup_at_start(ctx);
        saved::poll(self, ctx);
        while let Ok((id, action)) = self.session_actions.1.try_recv() {
            self.session_action(ctx, id, action);
        }
        let mut restored = Vec::new();
        // Each link once, however many of its screens have tabs.
        let mut links: Vec<Arc<Mutex<remote::Link>>> = Vec::new();
        for shared in &self.tabs {
            let link = shared.lock().unwrap().link.clone();
            if !links.iter().any(|l| Arc::ptr_eq(l, &link)) {
                links.push(link);
            }
        }
        for link in &links {
            let mut link_state = link.lock().unwrap();
            link_state.poll(ctx);
            if link_state.maintain_connection(ctx, &self.rt, &self.client) {
                restored.push(link.clone());
            }
            // Drops and the receipt's Files action also work with the parent minimized.
            if ctx.viewport_id() == egui::ViewportId::ROOT && !ctx.embed_viewports() {
                files::FileManager::show(&link_state.files, ctx, &self.rt, link_state.id);
                link_state.network_window(ctx, &self.rt);
            }
        }
        self.sync_screen_tabs(ctx, &links);
        let restored: Vec<u64> = restored.iter().flat_map(|link| self.link_tabs(link)).collect();
        if self.hidden
            || ctx.input(|i| i.raw.viewports.get(&egui::ViewportId::ROOT).is_some_and(|v| v.minimized == Some(true)))
        {
            self.session_tabs.lock().unwrap().hide_target();
        }
        let live: Vec<_> = std::iter::once(egui::ViewportId::ROOT)
            .chain(self.tabs.iter().map(|t| t.lock().unwrap().viewport_id()))
            .collect();
        self.session_tabs.lock().unwrap().retain_targets(&live);
        session_windows::show(
            &self.tabs,
            ctx,
            &self.rt,
            &self.session_actions.0,
            &self.session_tabs,
            self.t0.elapsed().as_secs_f64(),
            &window_title(self.org.as_deref()),
        );
        // Frame serials restart on a new session; discard cached old textures.
        if !restored.is_empty() {
            video::retain_streams(&self.render_state, |id| !restored.contains(&id));
        }
        if self.software.is_none()
            && let Some(rs) = frame.wgpu_render_state()
        {
            let info = rs.adapter.get_info();
            let software = video::draws_on_processor(&info);
            if software {
                tracing::info!("{} draws on the processor: animations run slowly to spare it", info.name);
            }
            self.software = Some(software);
        }
        // Runs even while the window is hidden in the tray.
        self.handle_events();
        meetings::poll(self, ctx);
        approval::poll(self, ctx);
        chats::poll(self, ctx);
        relay::tick(self, ctx);
        let title = window_title(self.org.as_deref());
        if self.window_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        self.update_tray();
        home::incoming_windows(self, ctx);
        // Windows inside the main one only when it's drawn: with nothing on
        // view, eframe runs `logic` without an egui pass, and what they
        // painted piled up until the window was shown again.
        if logic_draws(ctx) {
            saved::windows(self, ctx);
            manage::windows(self, ctx);
            self.station_switch_window(ctx);
            home::recent_prompt(self, ctx);
            quick_connect::window(self, ctx);
        }
        if self.start_hidden {
            self.start_hidden = false;
            self.set_visible(ctx, false);
        }
        let mut show = false;
        #[cfg(target_os = "macos")]
        if !self.links_installed {
            // AppKit sets its own 'GURL' handler while launching: take it back.
            self.links_installed = true;
            macos_links::install();
        }
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut requests: Vec<single::Request> =
            self.show_requests.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        #[cfg(target_os = "macos")]
        if let Some(rx) = &self.link_inbox {
            requests.extend(rx.try_iter());
        }
        for req in requests {
            show = true;
            if let single::Request::Link(url) = req {
                if url.starts_with("slipstream://meeting") {
                    self.meetings.join_text = url;
                    self.page = Page::Meetings;
                    continue;
                }
                match StationLink::parse(&url) {
                    Some(link) => self.start_link(ctx, link, true, true),
                    None => self.toast("That link isn't a Slipstream station link", pal::RED()),
                }
            }
        }
        while let Some(cmd) = self.tray.as_ref().and_then(|t| t.poll()) {
            match cmd {
                tray::TrayCmd::Show => show = true,
                tray::TrayCmd::Quit => {
                    self.quitting = true;
                    self.set_visible(ctx, true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if show {
            self.set_visible(ctx, true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // Closing quits, unless the user chose to keep running in the tray
        // (or the service hosts this computer: the app then sits in the
        // tray, unless they turned that off).
        let app = self.client.with_settings(|s| s.app.clone());
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.tray.is_some()
            && (app.run_in_tray || (cfg!(windows) && self.via_service && !app.hide_tray_with_service))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.client.settings().app.tray_hint_shown {
                self.set_visible(ctx, false);
            } else {
                self.tray_hint = true;
            }
        }
        // Keep tray/status fresh while hidden.
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        #[cfg(target_os = "android")]
        android::input(_ctx, raw);
        #[cfg(target_os = "linux")]
        desktop_drop::update_pointer(_ctx, raw);
        self.session_tabs.lock().unwrap().update_input(_ctx, raw);
        let root_input = raw.viewport_id == egui::ViewportId::ROOT;
        let focused_now = raw.focused;
        if root_input {
            self.window_focused = focused_now;
        }
        let target = route_session_input(&self.tabs, self.page, raw.viewport_id, focused_now);
        let dragging = self.session_tabs.lock().unwrap().dragging();
        let captured = !self.quick_connect.open
            && !dragging
            && focused_now
            && target.as_ref().is_some_and(|tab| tab.lock().unwrap().keyboard_captured());
        // A phone's soft keyboard types text, not keys.
        let wants_text = captured && target.as_ref().is_some_and(|tab| tab.lock().unwrap().wants_text());
        if !captured {
            // Ours: the usual clipboard shortcuts for egui's text fields.
            for ev in &mut raw.events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = *ev
                    && let Some(shortcut) = clipboard_shortcut(modifiers, key)
                {
                    *ev = match shortcut {
                        Shortcut::Cut => egui::Event::Cut,
                        Shortcut::Copy => egui::Event::Copy,
                        Shortcut::Paste => match slipstream_platform::clipboard::read_local() {
                            Some(slipstream_platform::clipboard::Clip::Text(t)) => {
                                egui::Event::Paste(t.replace("\r\n", "\n"))
                            }
                            _ => continue,
                        },
                    };
                }
            }
            return;
        }
        // Steal keyboard events so egui doesn't act on them (Tab focus
        // cycling, shortcuts…) and forward them to the remote machine.
        let mut pending_keys = Vec::new();
        let mut keep = Vec::with_capacity(raw.events.len());
        for ev in raw.events.drain(..) {
            match ev {
                egui::Event::Key { physical_key, key, pressed, repeat, modifiers } => {
                    // Ours, not theirs: the way out of full screen.
                    if key == egui::Key::Enter && modifiers.ctrl && modifiers.alt {
                        if pressed && !repeat {
                            pending_keys.push(remote::CapturedKey::ToggleFullscreen);
                        }
                        continue;
                    }
                    // A paste sends this computer's clipboard over first:
                    // text through the session, files by upload.
                    if pressed && !repeat && clipboard_shortcut(modifiers, key) == Some(Shortcut::Paste) {
                        use slipstream_platform::clipboard::{Clip, read_local};
                        match read_local() {
                            Some(Clip::Files(paths)) => {
                                pending_keys.push(remote::CapturedKey::PasteFiles(paths));
                                continue;
                            }
                            Some(Clip::Text(text)) => {
                                pending_keys.push(remote::CapturedKey::Shortcut("KeyV", Some(text)));
                                continue;
                            }
                            None => {}
                        }
                    }
                    let k = physical_key.unwrap_or(key);
                    pending_keys.push(remote::CapturedKey::Key { key: k, pressed, repeat });
                }
                egui::Event::Text(text) if wants_text => pending_keys.push(remote::CapturedKey::Text(text)),
                egui::Event::Text(_) | egui::Event::Ime(_) => {}
                other => keep.push(other),
            }
        }
        raw.events = keep;
        if let Some(target) = target {
            target.lock().unwrap().pending_keys.extend(pending_keys);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        graphics::frame();
        let ctx = ui.ctx().clone();
        let workstation =
            if let Page::Remote(id) = self.page { self.tab(id).map(|t| t.lock().unwrap().host_name()) } else { None };
        let body = theme::native_session_title_bar(ui, &window_title(self.org.as_deref()), workstation.as_deref());
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(body));
        // Clear of the status and navigation bars, the camera cutout and
        // the soft keyboard (the root Ui covers the whole screen).
        #[cfg(target_os = "android")]
        let ui = &mut ui.new_child(UiBuilder::new().max_rect(ctx.content_rect()));
        // Native tools are registered in logic, including while hidden.
        if ctx.embed_viewports() {
            let mut links: Vec<Arc<Mutex<remote::Link>>> = Vec::new();
            for shared in &self.tabs {
                let link = shared.lock().unwrap().link.clone();
                if links.iter().any(|l| Arc::ptr_eq(l, &link)) {
                    continue;
                }
                let link_state = link.lock().unwrap();
                link_state.network_window(&ctx, &self.rt);
                files::FileManager::show(&link_state.files, &ctx, &self.rt, link_state.id);
                drop(link_state);
                links.push(link);
            }
        }

        let entries: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let tab = tab.lock().unwrap();
                (!tab.detached).then(|| tab.strip_entry())
            })
            .collect();
        let mut content_ui = {
            let active = if let Page::Remote(id) = self.page { Some(id) } else { None };
            let visible = !self.hidden && ctx.input(|i| i.viewport().minimized != Some(true));
            let meeting = self.meetings.room_title();
            let meeting = meeting.as_deref().map(|title| (title, self.page == Page::Meetings));
            let (body, actions) =
                session_tabs::show(&self.session_tabs, ui, ui.max_rect(), &entries, active, true, visible, meeting);
            for (id, action) in actions {
                self.session_action(&ctx, id, action);
            }
            ui.new_child(UiBuilder::new().max_rect(body))
        };
        let ui = &mut content_ui;

        if let Page::Remote(id) = self.page
            && let Some(tab) = self.tab(id)
            && !tab.lock().unwrap().detached
        {
            let full = ui.max_rect();
            let action = tab.lock().unwrap().ui(ui, full, self.t0.elapsed().as_secs_f64(), &self.rt);
            self.session_action(&ctx, id, action);
        } else {
            if matches!(self.page, Page::Remote(_)) {
                self.page = Page::Home;
            }
            // Full screen belongs to a session; the other pages get the window back.
            for tab in &self.tabs {
                let mut tab = tab.lock().unwrap();
                if !tab.detached {
                    tab.leave_fullscreen(&ctx);
                }
            }
            if ctx.input(|i| i.viewport().fullscreen == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            // A meeting we're in fills the window below the tabs, like a workstation.
            if self.page == Page::Meetings && self.meetings.room_title().is_some() {
                let mut room = ui.new_child(UiBuilder::new().max_rect(ui.max_rect().shrink(6.0)));
                meetings::ui(self, &mut room);
            } else {
                let mut content = self.draw_frame(ui);
                if self.page == Page::Settings {
                    let bar = content.with_min_y(content.bottom() - settings::ACTIONS_HEIGHT);
                    settings::actions_ui(self, &mut ui.new_child(UiBuilder::new().max_rect(bar)));
                    content.set_bottom(bar.top());
                }
                let mut child = ui.new_child(UiBuilder::new().max_rect(content));
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
                    #[cfg(target_os = "android")]
                    android::keep_focus_in_view(ui);
                    match self.page {
                        Page::Home => home::ui(self, ui),
                        Page::Links => home::links_ui(self, ui),
                        Page::Meetings => meetings::ui(self, ui),
                        Page::Relay => relay::ui(self, ui),
                        Page::Settings => settings::ui(self, ui),
                        Page::About => settings::about_ui(self, ui),
                        Page::Remote(_) => {}
                    }
                });
            }
        }

        // Input and new video redraw at once. Beyond that: a remote screen
        // on view redraws as its frames arrive (redrawing at the display's
        // rate in between, 144 times a second on some, only competed with
        // decoding); elsewhere the console animates at up to 60 fps (30 when
        // the window isn't focused), or a few times a second when the
        // processor draws. Hidden or minimized, a slow tick keeps the state
        // fresh.
        if self.hidden || ctx.input(|i| i.viewport().minimized == Some(true)) {
            ctx.request_repaint_after(Duration::from_secs(1));
        } else if self.software == Some(true) {
            ctx.request_repaint_after(if self.window_focused {
                self.frame_interval()
            } else {
                Duration::from_millis(500)
            });
        } else if matches!(self.page, Page::Remote(_)) {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else if self.window_focused {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        self.draw_tray_hint(&ctx);
        self.draw_attempt_overlay(&ctx);
        self.draw_toasts(&ctx);
        #[cfg(target_os = "android")]
        android::hold_keyboard(&ctx);
        self.maybe_screenshot(&ctx);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shortcut {
    Cut,
    Copy,
    Paste,
}

/// The platform's clipboard shortcuts (as egui-winit would recognise them).
fn clipboard_shortcut(m: egui::Modifiers, key: egui::Key) -> Option<Shortcut> {
    use egui::Key;
    let win = cfg!(windows);
    match key {
        Key::Cut => Some(Shortcut::Cut),
        Key::Copy => Some(Shortcut::Copy),
        Key::Paste => Some(Shortcut::Paste),
        Key::X if m.command_only() => Some(Shortcut::Cut),
        Key::C if m.command_only() => Some(Shortcut::Copy),
        Key::V if m.command_only() => Some(Shortcut::Paste),
        Key::Delete if win && m.shift => Some(Shortcut::Cut),
        Key::Insert if win && m.ctrl => Some(Shortcut::Copy),
        Key::Insert if win && m.shift => Some(Shortcut::Paste),
        _ => None,
    }
}
