// Made by Nordan
mod health;
mod settings;
mod tools;
mod updates;
mod view;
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

pub fn run() -> Result<(), String> {
    let pixels = image::load_from_memory(PENGUIN)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let (width, height) = pixels.dimensions();
    let icon =
        window::icon::from_rgba(pixels.into_raw(), width, height).map_err(|e| e.to_string())?;
    let settings = window::Settings {
        icon: Some(icon),
        size: Size::new(1080., 720.),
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
        .title("LinuxCraft")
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
        .subscription(|_| {
            iced::Subscription::batch([
                iced::event::listen_with(|event, status, _| match event {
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
            ])
        })
        .run()
        .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Page(Page),
    Search,
    Collapse,
    Refresh,
    Health,
    Set(Choice),
    Open(usize),
    CopyApps,
    PasteApps,
    Filter(Id),
    Toggle(Id),
    Inspect(Id),
    Clear,
    Review,
    Apply,
    Back,
    Copy,
}

#[derive(Debug, Clone)]
enum Message {
    Activate(Action),
    Query(String),
    AppList(Option<String>),
    Key(keyboard::Event),
    Resize(Size),
    Loaded(Box<(System, Vec<Item>, Vec<tools::Tool>)>),
    HealthReport(String),
    Updated(updates::Status),
    Complete(Result<String, String>),
}

struct Review {
    title: Id,
    ids: Vec<Id>,
    steps: Vec<Step>,
}

enum Detail {
    Review(Review),
    Report {
        title: Id,
        body: String,
        failed: bool,
    },
}

struct App {
    system: System,
    items: Vec<Item>,
    tools: Vec<tools::Tool>,
    page: Page,
    query: String,
    filter: Id,
    queue: Vec<Id>,
    changed: Vec<Id>,
    detail: Option<Detail>,
    busy: Option<Id>,
    focus: Option<Action>,
    collapsed: bool,
    compact: bool,
    copied: bool,
    prefs: Preferences,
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

fn review_packages(ids: &[Id]) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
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
            .arg("--review")
            .args(ids)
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
            return Ok("Terminal closed. Check the refreshed package list for changes.".into());
        }
    }
    Err(format!(
        "No supported terminal opened. Run {} run {} in your terminal.",
        exe.display(),
        ids.join(" ")
    ))
}

impl App {
    fn new() -> (Self, Task<Message>) {
        let prefs = settings::config_path().and_then(|path| Preferences::read(&path));
        let config_error = prefs
            .as_ref()
            .err()
            .map(|e| format!("Cannot read settings. Your file was kept. {e}"));
        let mut app = Self {
            system: System::default(),
            items: vec![],
            tools: vec![],
            page: Page::Overview,
            query: String::new(),
            filter: "All",
            queue: vec![],
            changed: vec![],
            detail: None,
            busy: None,
            focus: None,
            collapsed: false,
            compact: false,
            copied: false,
            prefs: prefs.unwrap_or_default(),
            config_error,
            system_light: false,
            update_status: updates::Status::Idle,
            drift: None,
            check_tweaks: false,
        };
        let mut task = app.refresh();
        if app.prefs.updates != Updates::Off && app.config_error.is_none() {
            let install = app.prefs.updates == Updates::Install;
            task = Task::batch([task, app.check_updates(install)]);
        }
        (app, task)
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
            Theme(mode) => {
                self.prefs.appearance = mode;
                if mode == Appearance::System {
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
        self.busy = Some("Reading system information…");
        background(
            || {
                let system = System::detect();
                let items = catalog(&system);
                let tools = tools::discover(&system.desktop);
                Box::new((system, items, tools))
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
        for group in built_in.chain(native) {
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
            Ok(steps) => self.detail = Some(Detail::Review(Review { title, ids, steps })),
            Err(e) => self.report("Cannot build a plan", Err(e)),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Resize(size) => {
                let compact = size.width < 860.;
                if compact != self.compact {
                    self.compact = compact;
                    self.collapsed = compact;
                }
            }
            Message::Loaded(data) => {
                self.busy = None;
                (self.system, self.items, self.tools) = *data;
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
            Message::Updated(status) => self.update_status = status,
            Message::HealthReport(report) => {
                self.busy = None;
                self.report("Health check", Ok(report));
                return top();
            }
            Message::Complete(result) => {
                self.busy = None;
                let mut save = false;
                let title = match &self.detail {
                    Some(Detail::Review(review)) => {
                        if matches!(&result, Ok(message) if message!=cli::CANCELLED) {
                            self.queue.retain(|id| !review.ids.contains(id));
                            if review.steps[0].mode == Mode::Tweak {
                                let id = review.ids[0];
                                save = self.prefs.record(&review.steps[0], id);
                                if !self.changed.contains(&id) {
                                    self.changed.push(id);
                                }
                            }
                        }
                        review.title
                    }
                    _ => "Task result",
                };
                if save {
                    self.save_preferences();
                }
                self.report(title, result);
                return self.refresh();
            }
            _ if self.busy.is_some() => (),
            Message::Query(value) => {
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
                        return self.activate(action);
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

    fn activate(&mut self, action: Action) -> Task<Message> {
        use Action::*;
        self.copied = false;
        self.focus = None;
        match action {
            Page(page) => {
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
                if let Some(tool) = self.tools.get(index)
                    && let Err(error) = tool.open()
                {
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
                }
                self.focus = Some(Toggle(id));
                return Task::none();
            }
            Clear => {
                self.queue.clear();
                return Task::none();
            }
            Inspect(id) => self.review(vec![id], false),
            Review => self.review(self.queue.clone(), true),
            Apply => {
                let Some(Detail::Review(review)) = &self.detail else {
                    return Task::none();
                };
                let ids = review.ids.clone();
                let steps = review.steps.clone();
                let interactive = steps.iter().any(|s| s.mode == Mode::Interactive);
                self.busy = Some(if interactive {
                    "Review the commands in your terminal…"
                } else {
                    "Running command…"
                });
                return background(
                    move || {
                        if interactive {
                            return review_packages(&ids);
                        }
                        cli::inspect(&steps[0])
                    },
                    Message::Complete,
                );
            }
            Back => {
                if self.detail.take().is_none() {
                    self.query.clear();
                    self.filter = "All";
                }
            }
            Copy => {
                let body = match &self.detail {
                    Some(Detail::Review(review)) => preview(&review.steps),
                    Some(Detail::Report { body, .. }) => body.clone(),
                    None => self.system.report_for_sharing(),
                };
                self.copied = true;
                return clipboard::write(body);
            }
        }
        top()
    }

    fn controls(&self) -> Vec<Action> {
        let mut controls = vec![Action::Collapse];
        controls.push(Action::Search);
        controls.extend(Page::ALL.map(Action::Page));
        controls.push(Action::Page(Page::Settings));
        controls.push(Action::Set(Choice::QuickTheme));
        if let Some(detail) = &self.detail {
            controls.extend([Action::Back, Action::Copy]);
            if matches!(detail, Detail::Review(_)) {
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
            controls.push(Action::Refresh);
            if self.page == Page::Settings && self.query.is_empty() {
                controls.extend(self.settings_actions().into_iter().map(Action::Set));
            } else if self.page == Page::Overview && self.query.is_empty() {
                controls.push(Action::Copy);
            } else {
                if self.query.is_empty() && self.filters().len() > 2 {
                    controls.extend(self.filters().into_iter().map(Action::Filter))
                }
                controls.extend(self.visible().filter(|i| !i.installed).map(item_action));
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
            Action::Toggle(_) | Action::Inspect(_) | Action::Open(_)
        ) {
            let mut height = 0.;
            let mut group = "";
            let rows = self.visible().map(|i| (i.group, item_action(i)));
            let panels = self
                .visible_tools()
                .map(|(n, t)| (t.group, Action::Open(n)));
            for (name, action) in rows.chain(panels) {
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
    match item.page {
        Page::Apps | Page::Updates => Action::Toggle(item.id),
        _ => Action::Inspect(item.id),
    }
}

fn top() -> Task<Message> {
    operation::snap_to("content", RelativeOffset::START)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Manager;

    fn app() -> App {
        let (mut app, _) = App::new();
        let system = System {
            manager: Some(Manager::Pacman),
            ..System::default()
        };
        let items = catalog(&system);
        let _ = app.update(Message::Loaded(Box::new((system, items, vec![]))));
        app
    }

    #[test]
    fn queue_survives_search_review_and_back() {
        let mut app = app();
        let _ = app.update(Message::Query("firefox".into()));
        assert_eq!(app.visible().count(), 1);
        let _ = app.activate(Action::Toggle("firefox"));
        let _ = app.activate(Action::Page(Page::Updates));
        let _ = app.activate(Action::Toggle("upgrade"));
        let _ = app.activate(Action::Review);
        let Some(Detail::Review(review)) = &app.detail else {
            panic!("missing review")
        };
        assert_eq!(
            preview(&review.steps),
            "sudo pacman -Syu\nsudo pacman -S --needed firefox"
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
        let _ = app.update(Message::Loaded(Box::new((
            app.system.clone(),
            catalog(&app.system),
            vec![],
        ))));
        assert!(app.queue.is_empty());
    }
}
