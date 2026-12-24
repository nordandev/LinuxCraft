// Made by Nordan
mod health;
mod history;
mod hyprsave;
mod inline;
mod local;
mod network;
mod profiles;
mod settings;
mod smooth;
mod thumbnails;
mod time_machine;
mod tools;
mod trash;
mod tray;
mod updates;
mod view;
#[cfg(windows)]
mod windows_preview;
use settings::{Appearance, Choice, Preferences, Updates};

use crate::catalog::{Item, Mode, Page, Step, catalog, plan, preview};
use crate::cli;
use crate::system::{System, available};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::operation::{self, AbsoluteOffset, RelativeOffset};
use iced::{Element, Size, Task, Theme, clipboard, window};
use std::process::Command;

type Id = &'static str;
type Screen<'a> = Element<'a, Message>;
const PENGUIN: &[u8] = include_bytes!("../assets/linuxcraft.png");
const INITIAL_SIZE: Size = Size::new(1080., 720.);
const COMPACT_WIDTH: f32 = 860.;

pub fn run() -> Result<(), String> {
    let pixels = image::load_from_memory(PENGUIN)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = pixels.dimensions();
    let icon =
        window::icon::from_rgba(pixels.into_raw(), width, height).map_err(|e| e.to_string())?;
    let settings = window::Settings {
        icon: Some(icon),
        size: INITIAL_SIZE,
        min_size: Some(Size::new(760., 540.)),
        position: window::Position::Centered,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    let settings = window::Settings {
        platform_specific: window::settings::PlatformSpecific {
            application_id: "dev.nordan.LinuxCraft".into(),
            ..Default::default()
        },
        ..settings
    };
    iced::application(App::new, App::update, App::view)
        .antialiasing(true)
        .title(if cfg!(windows) {
            "LinuxCraft - Windows UI preview (sample data)"
        } else {
            "LinuxCraft"
        })
        .font(&include_bytes!("../assets/fonts/JetBrainsMonoNerdFont-Regular.ttf")[..])
        .font(&include_bytes!("../assets/fonts/JetBrainsMonoNerdFont-SemiBold.ttf")[..])
        .default_font(view::MONO)
        .theme(|app: &App| {
            if app.light() {
                Theme::Light
            } else {
                Theme::Dark
            }
        })
        .style(|app, _| iced::theme::Style {
            background_color: app.palette().base,
            text_color: app.palette().ink,
        })
        .window(settings)
        .subscription(|app| {
            iced::Subscription::batch([
                iced::event::listen_with(|event, status, _| match event {
                    iced::Event::Window(window::Event::Focused) => Some(Message::WindowFocus(true)),
                    iced::Event::Window(window::Event::Unfocused) => {
                        Some(Message::WindowFocus(false))
                    }
                    iced::Event::Keyboard(keyboard::Event::KeyPressed {
                        key: Key::Named(Named::Escape),
                        repeat: false,
                        ..
                    }) => Some(Message::Activate(Action::Back)),
                    iced::Event::Keyboard(key) if status == iced::event::Status::Ignored => {
                        Some(Message::Key(key))
                    }
                    _ => None,
                }),
                window::resize_events().map(|(_, size)| Message::Resize(size)),
                if app.notice.as_ref().is_some_and(inline::Notice::animating) {
                    window::frames().map(|now| Message::Notice(inline::Event::Frame(now)))
                } else {
                    iced::Subscription::none()
                },
                if app.animating_logo() {
                    iced::time::every(std::time::Duration::from_millis(60)).map(|_| Message::Spin)
                } else {
                    iced::Subscription::none()
                },
            ])
        })
        .run()
        .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Time(time_machine::Command),
    Page(Page),
    Search,
    Collapse,
    RotateLogo,
    Refresh,
    Health,
    Set(Choice),
    Open(usize),
    CopyApps,
    PasteApps,
    Filter(Id),
    Toggle(Id),
    Run(Id),
    Inspect(Id),
    Remove(Id),
    Local(local::Entry),
    Clear,
    Review,
    Apply,
    Back,
    Copy,
}

#[derive(Debug, Clone)]
enum Message {
    Machine(
        time_machine::Command,
        Result<time_machine::ResultSet, String>,
    ),
    Activate(Action),
    Ran(Id, Result<String, String>),
    Notice(inline::Event),
    PickAccent(settings::Accent),
    Query(String),
    Input(String),
    Prepared(local::Entry, Result<Box<local::Job>, String>),
    Listed(Id, Result<String, String>),
    AppList(Option<String>),
    Key(keyboard::Event),
    Resize(Size),
    WindowFocus(bool),
    Spin,
    Loaded(Box<Snapshot>),
    HealthReport(String),
    Updated(updates::Status),
    Complete(Result<String, String>),
}

#[derive(Debug, Clone)]
struct Snapshot {
    system: System,
    items: Vec<Item>,
    tools: Vec<tools::Tool>,
    local: Vec<local::Entry>,
}

impl Snapshot {
    fn new(system: System, items: Vec<Item>, tools: Vec<tools::Tool>) -> Self {
        let local = local::discover(&system);
        Self {
            system,
            items,
            tools,
            local,
        }
    }
}

struct Review {
    title: Id,
    ids: Vec<Id>,
    steps: Vec<Step>,
    removal: bool,
    warning: String,
    warn_before_run: bool,
}

enum Detail {
    Restore(time_machine::Command),
    Input(local::Entry, String),
    Confirm(local::Entry, Box<local::Job>),
    Review(Review),
    Report {
        title: Id,
        body: String,
        failed: bool,
    },
}

struct App {
    #[cfg(windows)]
    preview: bool,
    system: System,
    items: Vec<Item>,
    tools: Vec<tools::Tool>,
    local: Vec<local::Entry>,
    page: Page,
    machine: time_machine::Machine,
    query: String,
    filter: Id,
    queue: Vec<Id>,
    running: Vec<Id>,
    refresh_pending: bool,
    notice: Option<inline::Notice>,
    changed: Vec<Id>,
    hyprland: Vec<Step>,
    tray: tray::Tray,
    background_updates: bool,
    detail: Option<Detail>,
    busy: Option<Id>,
    focus: Option<Action>,
    collapsed: bool,
    window_width: f32,
    window_focused: bool,
    logo_frame: u16,
    desktop_motion: bool,
    copied: bool,
    prefs: Preferences,
    accent_draft: Option<settings::Accent>,
    config_error: Option<String>,
    system_light: bool,
    update_status: updates::Status,
    drift: Option<(usize, Vec<Id>)>,
    check_tweaks: bool,
}

fn background<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    finish: impl Fn(T) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async { tokio::task::spawn_blocking(job).await },
        move |result| match result {
            Ok(value) => finish(value),
            Err(e) => Message::Complete(Err(e.to_string())),
        },
    )
}

pub fn watch() -> Result<(), String> {
    tray::watch()
}

pub(crate) fn review_terminal(
    ids: &[&str],
    steps: &[Step],
    from_mcp: bool,
) -> Result<String, String> {
    let expected = preview(steps);
    let mut args = vec![expected.as_str()];
    args.extend_from_slice(ids);
    terminal(
        if from_mcp {
            "--review-request"
        } else {
            "--review-plan"
        },
        &args,
    )
}

fn terminal(flag: &str, ids: &[&str]) -> Result<String, String> {
    let exe = updates::launcher().map_err(|e| e.to_string())?;
    for (program, flags) in [
        ("foot", &[][..]),
        ("kitty", &[]),
        ("alacritty", &["-e"]),
        ("konsole", &["--nofork", "-e"]),
        ("gnome-terminal", &["--wait", "--"]),
        ("xfce4-terminal", &["--disable-server", "-x"]),
        ("x-terminal-emulator", &["-e"]),
        ("xterm", &["-e"]),
    ] {
        if program == "foot" && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            continue;
        }
        if !available(program) {
            continue;
        }
        let result = Command::new(program)
            .args(flags)
            .arg(&exe)
            .arg(flag)
            .args(ids)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .status();
        if let Ok(code) = result {
            if code.code() == Some(cli::CANCEL_CODE.into()) {
                return Ok(cli::CANCELLED.into());
            }
            if !code.success() {
                return Err(format!(
                    "{program} closed with {code}. Check the transaction before retrying."
                ));
            }
            return Ok("Terminal closed. Check the refreshed system state before retrying.".into());
        }
    }
    Err("No supported terminal opened. Check your terminal installation.".into())
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let prefs = if cfg!(windows) {
            Ok(Preferences::default())
        } else {
            settings::config_path().and_then(|path| Preferences::read(&path))
        };
        let config_error = prefs
            .as_ref()
            .err()
            .map(|e| format!("Cannot read settings. Your file was kept. {e}"));
        let mut app = Self {
            #[cfg(windows)]
            preview: true,
            system: System::default(),
            items: vec![],
            tools: vec![],
            local: vec![],
            page: Page::Overview,
            machine: time_machine::Machine::default(),
            query: String::new(),
            filter: "All",
            queue: vec![],
            running: vec![],
            refresh_pending: false,
            notice: None,
            changed: vec![],
            hyprland: vec![],
            tray: tray::Tray::default(),
            background_updates: !cfg!(windows) && tray::enabled(),
            detail: None,
            busy: None,
            focus: None,
            collapsed: false,
            window_width: INITIAL_SIZE.width,
            window_focused: true,
            logo_frame: 0,
            desktop_motion: true,
            copied: false,
            prefs: prefs.unwrap_or_default(),
            accent_draft: None,
            config_error,
            system_light: false,
            update_status: updates::Status::Idle,
            drift: None,
            check_tweaks: false,
        };
        #[cfg(windows)]
        if app.preview {
            app.load_preview();
            return (app, Task::none());
        }
        let mut task = app.refresh();
        if app.prefs.updates != Updates::Off && app.config_error.is_none() {
            let install = app.prefs.updates == Updates::Install;
            task = Task::batch([task, app.check_updates(install)]);
        }
        (app, task)
    }

    fn rotate_logo(&self) -> bool {
        self.prefs.rotate_logo.unwrap_or(self.desktop_motion)
    }

    fn animating_logo(&self) -> bool {
        self.window_focused
            && self.page == Page::Overview
            && self.detail.is_none()
            && self.query.is_empty()
            && !self.system.distro.is_empty()
            && self.rotate_logo()
    }

    fn light(&self) -> bool {
        self.prefs.appearance == Appearance::Light
            || (self.prefs.appearance == Appearance::System && self.system_light)
    }

    fn check_updates(&mut self, install: bool) -> Task<Message> {
        if matches!(
            self.update_status,
            updates::Status::Checking | updates::Status::Installed(_)
        ) {
            return Task::none();
        }
        self.update_status = updates::Status::Checking;
        background(move || updates::check(install), Message::Updated)
    }

    fn save_preferences(&mut self) {
        if cfg!(windows) {
            return;
        }
        if self.config_error.is_none()
            && let Err(e) = settings::config_path().and_then(|path| self.prefs.save(&path))
        {
            self.config_error = Some(format!(
                "Changes only apply to this window. Could not save settings. {e}"
            ));
        }
    }

    fn configure(&mut self, choice: Choice) -> Task<Message> {
        use Choice::*;
        match choice {
            DefaultAccent => {
                self.accent_draft = Some(settings::Accent::default());
                return Task::none();
            }
            CancelAccent => {
                self.accent_draft = None;
                return Task::none();
            }
            SaveAccent => {
                if let Some(accent) = self.accent_draft.take() {
                    self.prefs.accent = accent;
                    #[cfg(windows)]
                    self.save_preview_accent();
                }
            }
            Theme(mode) => {
                self.prefs.appearance = mode;
                if mode == Appearance::System && !cfg!(windows) {
                    self.system_light = settings::system_light();
                }
            }
            QuickTheme => {
                self.prefs.appearance = if self.light() {
                    Appearance::Dark
                } else {
                    Appearance::Light
                }
            }
            Update(mode) => self.prefs.updates = mode,
            Interval(days) => self.prefs.days = days,
            AfterKernel => {
                self.prefs.after_kernel = !self.prefs.after_kernel;
                self.prefs.kernel = self.system.kernel.clone();
            }
            Tips => self.prefs.tips = !self.prefs.tips,
            History => self.prefs.history = !self.prefs.history,
            BackgroundUpdates => {
                let enable = !self.background_updates;
                match tray::autostart(enable) {
                    Ok(()) => self.background_updates = enable,
                    Err(error) => self.report("Background update checks", Err(error)),
                }
                return top();
            }
            Tray => {
                self.prefs.tray = !self.prefs.tray;
                self.tray.sync(self.prefs.tray, &self.update_status);
            }
            CheckTweaks => {
                self.check_tweaks = true;
                return self.refresh();
            }
            CheckUpdates => return self.check_updates(false),
            Install => return self.check_updates(true),
            Guide => {
                self.report("Getting started", Ok(settings::GUIDE.into()));
                return top();
            }
            Website | Support => {
                let url = if choice == Website {
                    "https://windowcraft.dev"
                } else {
                    "mailto:support@windowcraft.dev"
                };
                match Command::new("xdg-open").arg(url).spawn() {
                    Ok(mut child) => {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    }
                    Err(e) => self.report("Could not open link", Err(e.to_string())),
                }
                return Task::none();
            }
        }
        self.save_preferences();
        Task::none()
    }

    fn refresh(&mut self) -> Task<Message> {
        if !self.running.is_empty() {
            self.refresh_pending = true;
            return Task::none();
        }
        self.refresh_pending = false;
        self.busy = Some("Reading system information…");
        background(
            || {
                let system = System::detect();
                let items = catalog(&system);
                let tools = tools::discover(&system.desktop);
                Box::new(Snapshot::new(system, items, tools))
            },
            Message::Loaded,
        )
    }

    fn visible(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| {
            if !self.query.is_empty() {
                return item.matches(&self.query);
            }
            item.page == self.page
                && match self.filter {
                    "All" => true,
                    "Installed" => item.installed,
                    "Changed" => self.changed.contains(&item.id),
                    group => item.group == group,
                }
        })
    }

    fn visible_tools(&self) -> impl Iterator<Item = (usize, &tools::Tool)> {
        self.tools.iter().enumerate().filter(|(_, tool)| {
            if self.query.is_empty() {
                tool.page == self.page && (self.filter == "All" || self.filter == tool.group)
            } else {
                tool.matches(&self.query)
            }
        })
    }

    fn filters(&self) -> Vec<Id> {
        let mut groups = vec!["All"];
        let built_in = self
            .items
            .iter()
            .filter(|i| i.page == self.page)
            .map(|i| i.group);
        let native = self
            .tools
            .iter()
            .filter(|t| t.page == self.page)
            .map(|t| t.group);
        let local = self
            .local
            .iter()
            .filter(|e| e.page == self.page)
            .map(|e| e.group);
        for group in built_in.chain(native).chain(local) {
            if !groups.contains(&group) {
                groups.push(group)
            }
        }
        if self.page == Page::Apps && self.system.packages.is_some() {
            groups.push("Installed")
        }
        if self.page == Page::Tweaks && !self.changed.is_empty() {
            groups.push("Changed")
        }
        groups
    }

    fn report(&mut self, title: Id, result: Result<String, String>) {
        self.copied = false;
        self.detail = Some(Detail::Report {
            title,
            failed: result.is_err(),
            body: result.unwrap_or_else(|e| e),
        });
    }

    fn review(&mut self, ids: Vec<Id>, from_queue: bool) {
        let title = if from_queue {
            "Selected tasks"
        } else {
            self.items
                .iter()
                .find(|i| i.id == ids[0])
                .map_or("Review command", |i| i.title)
        };
        match plan(&self.items, &ids) {
            Ok(steps) => {
                let warn_before_run = !from_queue
                    && self
                        .items
                        .iter()
                        .any(|item| ids.contains(&item.id) && item.high_risk());
                let warning = self
                    .items
                    .iter()
                    .filter(|item| {
                        ids.contains(&item.id)
                            && item.page != Page::Apps
                            && item.step.mode == Mode::Interactive
                    })
                    .map(Item::risk_detail)
                    .collect::<Vec<_>>()
                    .join("\n");
                self.detail = Some(Detail::Review(Review {
                    title,
                    ids,
                    steps,
                    removal: false,
                    warn_before_run,
                    warning,
                }));
            }
            Err(e) => self.report("Cannot build a plan", Err(e)),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Machine(command, result) => return self.finish_machine(command, result),
            Message::Ran(id, result) => return self.finish_inline(id, result),
            Message::Notice(event) => return self.update_notice(event),
            Message::WindowFocus(focused) => self.window_focused = focused,
            Message::Spin if self.animating_logo() => {
                self.logo_frame = (self.logo_frame + 1) % view::SPIN_FRAMES;
            }
            Message::Resize(size) => {
                let compact = size.width < COMPACT_WIDTH;
                if compact != (self.window_width < COMPACT_WIDTH) {
                    self.collapsed = compact;
                }
                self.window_width = size.width;
            }
            Message::Loaded(data) => {
                self.busy = None;
                self.machine.reload();
                let Snapshot {
                    system,
                    items,
                    tools,
                    local,
                } = *data;
                self.system = system;
                self.items = items;
                self.tools = tools;
                self.local = local;
                self.desktop_motion = settings::desktop_motion(&self.system.desktop, &self.items);
                if self.prefs.appearance == Appearance::System {
                    self.system_light = settings::system_light();
                }
                if self.check_tweaks || self.prefs.due(&self.system.kernel, settings::now()) {
                    self.check_tweaks = false;
                    self.drift = Some(self.prefs.compare(&self.items));
                    self.prefs.checked = settings::now();
                    self.prefs.kernel = self.system.kernel.clone();
                    self.save_preferences();
                } else if self.drift.is_some() {
                    self.drift = Some(self.prefs.compare(&self.items));
                }
                if !self.filters().contains(&self.filter) {
                    self.filter = "All";
                }
                self.queue
                    .retain(|id| self.items.iter().any(|i| i.id == *id && !i.installed));
            }
            Message::Updated(status) => {
                self.tray.sync(self.prefs.tray, &status);
                self.update_status = status;
            }
            Message::Listed(title, result) => {
                self.busy = None;
                self.report(title, result);
                return top();
            }
            Message::Prepared(entry, result) => {
                self.busy = None;
                match result {
                    Ok(job) => self.detail = Some(Detail::Confirm(entry, job)),
                    Err(e) => self.report(entry.title, Err(e)),
                }
                if self.warning_open() {
                    self.focus = Some(Action::Back);
                    return operation::focus("no-input");
                }
                return top();
            }
            Message::HealthReport(report) => {
                self.busy = None;
                self.report("Health check", Ok(report));
                return top();
            }
            Message::Complete(mut result) => {
                self.busy = None;
                let completed = matches!(&result, Ok(message) if message!=cli::CANCELLED);
                let mut save = false;
                if self.prefs.history {
                    let (ids, terminal) = match &self.detail {
                        Some(Detail::Review(review)) => {
                            let mut ids = review.ids.clone();
                            if review.removal {
                                ids.insert(0, "remove");
                            }
                            (
                                ids,
                                review.steps.iter().any(|s| s.mode == Mode::Interactive),
                            )
                        }
                        Some(Detail::Confirm(e, _)) if e.id != "clear-history" => (
                            vec![e.id],
                            crate::advanced::find(e.id).is_some()
                                || matches!(
                                    e.id,
                                    "custom-command" | "swap-create" | "tpm-enroll" | "io-change"
                                ),
                        ),
                        _ => (vec![], false),
                    };
                    let outcome = match &result {
                        Err(_) => "failed",
                        Ok(s) if s == cli::CANCELLED => "cancelled",
                        Ok(_) if terminal => "terminal",
                        Ok(_) => "ok",
                    };
                    if !ids.is_empty()
                        && let Err(e) = history::record(&ids, outcome)
                    {
                        let (Ok(body) | Err(body)) = &mut result;
                        body.push_str(&format!("\nHistory unavailable. {e}"));
                    }
                }
                let title = match &self.detail {
                    Some(Detail::Confirm(entry, _)) => entry.title,
                    Some(Detail::Review(review)) => {
                        if completed {
                            self.queue.retain(|id| !review.ids.contains(id));
                            for item in self.items.iter().filter(|i| {
                                review.ids.contains(&i.id) && i.step.mode == Mode::Tweak
                            }) {
                                save |= inline::record_tweak(
                                    &mut self.prefs,
                                    &mut self.hyprland,
                                    &mut self.changed,
                                    item,
                                );
                            }
                        }
                        review.title
                    }
                    _ => "Task result",
                };
                if save {
                    self.save_preferences();
                }
                if matches!(&self.detail, Some(Detail::Confirm(_, job)) if matches!(job.as_ref(), local::Job::Network(..)))
                    || matches!(&self.detail, Some(Detail::Review(review)) if review.steps.iter().all(|step| step.mode == Mode::Inspect))
                {
                    self.detail = None;
                    return self.notify(title, result);
                }
                self.report(title, result);
                return self.refresh();
            }
            _ if self.busy.is_some() => (),
            Message::Query(_) | Message::AppList(_) if self.warning_open() => (),
            Message::PickAccent(accent) => self.accent_draft = Some(accent),
            Message::Input(value) => {
                if let Some(Detail::Input(_, input)) = &mut self.detail {
                    *input = value;
                }
            }
            Message::Query(value) => {
                self.accent_draft = None;
                self.focus = Some(Action::Search);
                self.query = value;
                self.detail = None;
                self.filter = "All";
                return top();
            }
            Message::Key(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            }) => match key.as_ref() {
                Key::Character("q") if modifiers.control() => return iced::exit(),
                Key::Named(Named::Enter)
                    if modifiers.control()
                        && !repeat
                        && self.detail.is_none()
                        && !self.queue.is_empty() =>
                {
                    return self.activate(Action::Review);
                }
                Key::Character("k" | "f") if modifiers.control() => {
                    return self.activate(Action::Search);
                }
                Key::Named(Named::Tab) => return self.cycle(modifiers.shift()),
                Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                    return self.cycle(key == Key::Named(Named::ArrowUp));
                }
                Key::Named(Named::Enter | Named::Space) if !repeat => {
                    if let Some(action) = self.focus {
                        let task = self.activate(action);
                        if matches!(action, Action::Toggle(_) | Action::Run(_))
                            && !self.warning_open()
                        {
                            self.focus = Some(action);
                        }
                        return task;
                    }
                }
                Key::Named(Named::PageDown | Named::PageUp) => {
                    let y = if key == Key::Named(Named::PageDown) {
                        250.
                    } else {
                        -250.
                    };
                    return operation::scroll_by("content", AbsoluteOffset { x: 0., y });
                }
                _ => (),
            },
            Message::Activate(action) => return self.activate(action),
            Message::AppList(data) => {
                match self.import_apps(data.as_deref().unwrap_or_default()) {
                    Ok(()) => self.review(self.queue.clone(), true),
                    Err(e) => self.report("Cannot load app list", Err(e)),
                }
                return top();
            }
            _ => (),
        }
        Task::none()
    }

    fn selected_apps(&self) -> impl Iterator<Item = Id> + '_ {
        self.items
            .iter()
            .filter(|item| item.page == Page::Apps && self.queue.contains(&item.id))
            .map(|item| item.id)
    }

    fn import_apps(&mut self, data: &str) -> Result<(), String> {
        let mut lines = data.lines();
        if lines.next() != Some("LinuxCraft apps v1") || data.len() > 32768 {
            return Err(
                "Copy an app list from LinuxCraft first. Your selection is unchanged.".into(),
            );
        }
        let mut next = self.queue.clone();
        for id in lines.map(str::trim).filter(|id| !id.is_empty()) {
            let Some(item) = self
                .items
                .iter()
                .find(|i| i.page == Page::Apps && i.id == id)
            else {
                return Err("This list includes unavailable apps. Check your repositories and try again. Your selection is unchanged.".into());
            };
            if !item.installed && !next.contains(&item.id) {
                next.push(item.id);
            }
        }
        if next == self.queue {
            return Err("The list has no new apps to add.".into());
        }
        plan(&self.items, &next)?;
        self.queue = next;
        Ok(())
    }

    fn warning_open(&self) -> bool {
        match &self.detail {
            Some(Detail::Restore(_)) => true,
            Some(Detail::Review(review)) => review.warn_before_run,
            Some(Detail::Confirm(entry, _)) => {
                entry.input.is_none() && entry.detail.starts_with("High risk")
            }
            _ => false,
        }
    }

    fn activate(&mut self, action: Action) -> Task<Message> {
        use Action::*;
        if self.warning_open() {
            match action {
                Back => {
                    self.detail = None;
                    self.focus = None;
                    return Task::none();
                }
                Apply => {
                    if let Some(Detail::Restore(command)) = self.detail {
                        return self.run_machine(command);
                    }
                }
                _ => return Task::none(),
            }
        }
        self.copied = false;
        self.focus = None;
        if let Time(command) = action {
            return self.machine_action(command);
        }
        #[cfg(windows)]
        if self.preview
            && let Some(task) = self.preview_action(action)
        {
            return task;
        }
        match action {
            Time(_) => unreachable!(),
            Page(page) => {
                self.dismiss_notice();
                self.accent_draft = None;
                self.page = page;
                self.query.clear();
                self.detail = None;
                self.filter = "All";
            }
            Collapse => {
                self.collapsed = !self.collapsed;
                return Task::none();
            }
            Search => {
                self.collapsed = false;
                self.focus = Some(Search);
                return Task::batch([operation::focus("search"), operation::select_all("search")]);
            }
            RotateLogo => {
                self.prefs.rotate_logo = Some(!self.rotate_logo());
                self.logo_frame = 0;
                self.save_preferences();
                return Task::none();
            }
            Refresh => return self.refresh(),
            Set(choice) => return self.configure(choice),
            Health => {
                self.busy = Some("Checking system health…");
                return background(health::report, Message::HealthReport);
            }
            CopyApps => {
                let apps = self.selected_apps().collect::<Vec<_>>().join("\n");
                self.copied = true;
                return clipboard::write(format!("LinuxCraft apps v1\n{apps}\n"));
            }
            PasteApps => return clipboard::read().map(Message::AppList),
            Open(index) => {
                let Some(tool) = self.tools.get(index) else {
                    return Task::none();
                };
                if tool.high_risk() {
                    self.review_tool(tool.clone());
                } else if let Err(error) = tool.open() {
                    self.report("Could not open tool", Err(error));
                } else {
                    self.focus = Some(action);
                    return Task::none();
                }
            }
            Filter(group) => self.filter = group,
            Toggle(id) => {
                if self.queue.contains(&id) {
                    self.queue.retain(|x| *x != id);
                } else {
                    self.queue.push(id);
                    if let Some(item) = self
                        .items
                        .iter()
                        .find(|item| item.id == id && item.high_risk())
                    {
                        return self.notify(item.title, Ok(item.risk_detail()));
                    }
                }
                return Task::none();
            }
            Clear => {
                self.queue.clear();
                return Task::none();
            }
            Run(id) => return self.run_inline(id),
            Inspect(id) => self.review(vec![id], false),
            Local(entry) => return self.start_local(entry),
            Remove(id) => {
                if let Some(item) = self.items.iter().find(|i| i.id == id) {
                    match crate::catalog::removal::plan(item) {
                        Ok(step)=>self.detail=Some(Detail::Review(crate::gui::Review{
                            title:item.title, ids:vec![id], steps:vec![step], removal:true, warn_before_run:true,
                            warning:"High risk. Removal can affect other applications. Check the package manager's final list.".into()
                        })),
                        Err(e)=>self.report("Cannot remove app",Err(e)),
                    }
                }
            }
            Review => self.review(self.queue.clone(), true),
            Apply => {
                if let Some(Detail::Input(entry, value)) = &self.detail {
                    return self.submit_input(*entry, value.clone());
                }
                if let Some(Detail::Confirm(_, job)) = &self.detail {
                    let job = job.clone();
                    self.busy = Some("Running task...");
                    return background(move || job.apply(), Message::Complete);
                }
                let Some(Detail::Review(review)) = &self.detail else {
                    return Task::none();
                };
                let ids = review.ids.clone();
                let steps = review.steps.clone();
                let removal = review.removal;
                let interactive = steps.iter().any(|s| s.mode == Mode::Interactive);
                self.busy = Some(if interactive {
                    "Review the commands in your terminal…"
                } else {
                    "Running command…"
                });
                return background(
                    move || {
                        if removal {
                            return terminal("--review-remove", &[ids[0], &steps[0].line()]);
                        }
                        if interactive {
                            return review_terminal(&ids, &steps, false);
                        }
                        steps
                            .iter()
                            .map(cli::inspect)
                            .collect::<Result<Vec<_>, _>>()
                            .map(|reports| reports.join("\n"))
                    },
                    Message::Complete,
                );
            }
            Back => {
                if self.dismiss_notice() && self.detail.is_none() {
                    return Task::none();
                }
                self.accent_draft = None;
                if self.detail.take().is_none() {
                    self.query.clear();
                    self.filter = "All";
                }
            }
            Copy => {
                let body = match &self.detail {
                    Some(Detail::Input(..) | Detail::Restore(_)) => return Task::none(),
                    Some(Detail::Confirm(_, job)) => job.describe(),
                    Some(Detail::Review(review)) => preview(&review.steps),
                    Some(Detail::Report { body, .. }) => body.clone(),
                    None => self.system.report_for_sharing(),
                };
                self.copied = true;
                return clipboard::write(body);
            }
        }
        if self.warning_open() {
            self.focus = Some(Back);
            return operation::focus("no-input");
        }
        top()
    }

    fn controls(&self) -> Vec<Action> {
        if self.warning_open() {
            return vec![Action::Back, Action::Apply];
        }
        let mut controls = vec![Action::Collapse];
        controls.push(Action::Search);
        controls.extend(Page::ALL.map(Action::Page));
        controls.push(Action::Page(Page::TimeMachine));
        controls.push(Action::Page(Page::Settings));
        controls.push(Action::Set(Choice::QuickTheme));
        if let Some(detail) = &self.detail {
            controls.push(Action::Back);
            if !matches!(detail, Detail::Input(..)) {
                controls.push(Action::Copy);
            }
            if !matches!(detail, Detail::Report { .. }) {
                controls.push(Action::Apply)
            }
        } else {
            if self.page == Page::Diagnostics && self.query.is_empty() {
                controls.push(Action::Health);
            }
            if self.page == Page::Apps && self.query.is_empty() {
                if self.selected_apps().next().is_some() {
                    controls.push(Action::CopyApps);
                }
                controls.push(Action::PasteApps);
            }
            if self.page == Page::Overview && self.query.is_empty() {
                controls.push(Action::RotateLogo);
            }
            controls.push(Action::Refresh);
            if self.page == Page::TimeMachine && self.query.is_empty() {
                controls.extend(self.time_controls());
            } else if self.page == Page::Settings && self.query.is_empty() {
                controls.extend(self.settings_actions().into_iter().map(Action::Set));
            } else if self.page == Page::Overview && self.query.is_empty() {
                controls.push(Action::Copy);
            } else {
                if self.query.is_empty() && self.filters().len() > 2 {
                    controls.extend(self.filters().into_iter().map(Action::Filter))
                }
                controls.extend(
                    self.visible()
                        .filter(|i| !i.installed || crate::catalog::removal::plan(i).is_ok())
                        .map(item_action),
                );
                controls.extend(self.visible_local().map(Action::Local));
                controls.extend(self.visible_tools().map(|(index, _)| Action::Open(index)));
            }
            if !self.queue.is_empty() {
                controls.extend([Action::Clear, Action::Review])
            }
        }
        controls
    }

    fn cycle(&mut self, previous: bool) -> Task<Message> {
        let order = self.controls();
        let current = order.iter().position(|a| Some(*a) == self.focus);
        let index = match (current, previous) {
            (Some(i), true) => (i + order.len() - 1) % order.len(),
            (Some(i), false) => (i + 1) % order.len(),
            (None, true) => order.len() - 1,
            (None, false) => 0,
        };
        let next = order[index];
        if next == Action::Search && !self.collapsed {
            return self.activate(next);
        }
        self.focus = Some(next);
        let mut tasks = vec![operation::focus("no-input")];
        if let Action::Set(choice) = next
            && let Some(n) = self.settings_actions().iter().position(|v| *v == choice)
        {
            tasks.push(operation::snap_to(
                "content",
                RelativeOffset {
                    x: 0.,
                    y: if n < 6 {
                        0.
                    } else if n < 11 {
                        0.45
                    } else {
                        1.
                    },
                },
            ));
        }
        if matches!(
            next,
            Action::Toggle(_)
                | Action::Run(_)
                | Action::Inspect(_)
                | Action::Open(_)
                | Action::Remove(_)
                | Action::Local(_)
        ) {
            let mut height = 0.;
            let mut group = "";
            let rows = self.visible().map(|i| (i.group, item_action(i)));
            let panels = self
                .visible_tools()
                .map(|(n, t)| (t.group, Action::Open(n)));
            let local = self.visible_local().map(|e| (e.group, Action::Local(e)));
            for (name, action) in rows.chain(local).chain(panels) {
                if group != name {
                    height += 40.;
                    group = name
                }
                if action == next {
                    break;
                }
                height += 54.;
            }
            tasks.push(operation::scroll_to(
                "content",
                AbsoluteOffset {
                    x: 0.,
                    y: (height - 130_f32).max(0.),
                },
            ));
        }
        Task::batch(tasks)
    }
}

fn item_action(item: &Item) -> Action {
    if item.installed {
        return Action::Remove(item.id);
    }
    match item.page {
        Page::Apps | Page::Updates => Action::Toggle(item.id),
        _ if item.switch_state().is_some() || item.step.mode == Mode::Inspect => {
            Action::Run(item.id)
        }
        _ => Action::Inspect(item.id),
    }
}

fn top() -> Task<Message> {
    iced::advanced::widget::operate(smooth::ScrollToTop(iced::widget::Id::new("content")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Manager;

    fn app() -> App {
        let (mut app, _) = App::new();
        #[cfg(windows)]
        {
            app.preview = false;
        }
        let system = System {
            manager: Some(Manager::Pacman),
            ..System::default()
        };
        let items = catalog(&system);
        let _ = app.update(Message::Loaded(Box::new(Snapshot::new(
            system,
            items,
            vec![],
        ))));
        app
    }

    #[test]
    fn rotation_only_ticks_on_the_visible_focused_overview() {
        let mut app = app();
        app.system.distro = "Arch Linux".into();
        app.prefs.rotate_logo = Some(true);
        assert!(app.animating_logo());
        let _ = app.update(Message::Spin);
        assert_eq!(app.logo_frame, 1);
        let _ = app.update(Message::WindowFocus(false));
        let _ = app.update(Message::Spin);
        assert_eq!(app.logo_frame, 1);
        let _ = app.update(Message::WindowFocus(true));
        app.query = "disk".into();
        assert!(!app.animating_logo());
        app.query.clear();
        app.page = Page::Settings;
        assert!(!app.animating_logo());
        app.page = Page::Overview;
        app.prefs.rotate_logo = None;
        app.desktop_motion = false;
        assert!(!app.animating_logo());
        app.desktop_motion = true;
        assert!(app.animating_logo());
    }

    #[test]
    fn local_search_shows_a_review_before_running_a_custom_command() {
        let mut app = app();
        let _ = app.update(Message::Query("custom-command".into()));
        let entry = app.visible_local().next().unwrap();
        let _ = app.activate(Action::Local(entry));
        assert!(matches!(app.detail, Some(Detail::Input(..))));
        let _ = app.update(Message::Input("/bin/echo test".into()));
        let _ = app.activate(Action::Apply);
        assert!(matches!(app.detail, Some(Detail::Confirm(..))));
        assert!(app.busy.is_none());
        let _ = app.activate(Action::Back);
        assert!(app.detail.is_none());
    }

    #[test]
    fn removal_review_is_separate_from_install_selection() {
        let mut app = app();
        let firefox = app.items.iter_mut().find(|i| i.id == "firefox").unwrap();
        firefox.installed = true;
        let action = item_action(firefox);
        let _ = app.activate(action);
        let Some(Detail::Review(review)) = app.detail else {
            panic!("expected a removal review")
        };
        assert!(review.removal && review.warning.contains("High risk"));
        assert!(app.queue.is_empty());
        assert!(review.steps[0].line().starts_with("sudo pacman -R"));
    }

    #[test]
    fn queue_survives_search_review_and_back() {
        let mut app = app();
        let _ = app.update(Message::Query("firefox".into()));
        // Hosts with Firefox installed also list browser settings and cleanup tasks.
        let package = app
            .visible()
            .find(|item| item.page == Page::Apps && item.id == "firefox")
            .expect("Firefox package in search results");
        let action = item_action(package);
        assert!(!app.visible().any(|item| item.id == "upgrade"));
        let _ = app.activate(action);
        let _ = app.activate(Action::Page(Page::Updates));
        let _ = app.activate(Action::Toggle("upgrade"));
        let _ = app.activate(Action::Review);
        let Some(Detail::Review(review)) = &app.detail else {
            panic!("missing review")
        };
        assert_eq!(
            preview(&review.steps),
            "sudo -v\nsudo -n pacman -Syu\nsudo -n pacman -S --needed firefox"
        );
        let _ = app.activate(Action::Back);
        assert_eq!(app.queue, ["firefox", "upgrade"]);
        assert!(app.detail.is_none());
    }

    #[test]
    fn imports_app_ids_only_and_never_partially_applies_a_list() {
        let mut app = app();
        let _ = app.activate(Action::Toggle("firefox"));
        for data in [
            "firefox",
            "LinuxCraft apps v1\ngit\nupgrade",
            "LinuxCraft apps v1\ngit\n--help",
            "LinuxCraft apps v1\ngit; id",
        ] {
            assert!(app.import_apps(data).is_err());
            assert_eq!(app.queue, ["firefox"]);
        }
        app.import_apps("LinuxCraft apps v1\ngit\nfirefox\ngit\n")
            .unwrap();
        assert_eq!(app.queue, ["firefox", "git"]);
    }

    #[test]
    fn cancellation_keeps_selection() {
        let mut app = app();
        let _ = app.activate(Action::Toggle("firefox"));
        let _ = app.activate(Action::Review);
        let _ = app.update(Message::Complete(Ok(cli::CANCELLED.into())));
        assert_eq!(app.queue, ["firefox"]);
        assert!(matches!(
            app.detail,
            Some(Detail::Report { failed: false, .. })
        ));
    }

    #[test]
    fn refresh_prunes_newly_installed_packages() {
        let mut app = app();
        let _ = app.activate(Action::Toggle("firefox"));
        app.system.packages = Some(["firefox".to_string()].into());
        let _ = app.update(Message::Loaded(Box::new(Snapshot::new(
            app.system.clone(),
            catalog(&app.system),
            vec![],
        ))));
        assert!(app.queue.is_empty());
    }
}
