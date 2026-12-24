// Made by Nordan
use super::{Action, App, Detail, Id, Item, Message, cli, history, inline, settings};
use iced::{Task, widget::operation};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io, time::SystemTime};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    Expand(usize),
    Undo(usize),
    Rollback(usize),
    Repair,
    Export,
    Flip(Id),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Timeline {
    revision: u64,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Change {
    pub session: u64,
    pub time: u64,
    pub repair: bool,
    pub title: String,
    key: String,
    pub before: bool,
    pub verified: bool,
    pub undone: bool,
}

#[derive(Default)]
pub(super) struct Machine {
    pub log: Timeline,
    pub error: Option<String>,
    pub expanded: Option<usize>,
    session: u64,
}

#[derive(Clone, Debug)]
pub(super) struct ResultSet {
    log: Timeline,
    completed: Vec<(Id, bool)>,
    errors: Vec<String>,
}

// Only the live catalog supplies executable steps. A saved key is for matching only.
fn key(item: &Item) -> String {
    let args = &item.step.args[..item.step.args.len() - 1];
    format!("{}/{}/{}", item.step.program, item.id, args.join(" "))
}

fn session_id() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}

impl Change {
    pub fn item<'a>(&self, items: &'a [Item]) -> Option<&'a Item> {
        items.iter().find(|item| {
            self.key.starts_with(item.step.program)
                && self.key.split('/').nth(1) == Some(item.id)
                && item.switch_state().is_some()
                && key(item) == self.key
        })
    }
}

impl Timeline {
    fn read() -> Result<Self, String> {
        if cfg!(windows) {
            return Ok(Self::default());
        }
        let path = history::dir()?.join("time-machine.json");
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let file = fs::File::open(path).map_err(|e| e.to_string())?;
                serde_json::from_reader(io::BufReader::new(file)).map_err(|e| e.to_string())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            _ => Err("Cannot read the Time Machine file. Check its type and permissions.".into()),
        }
    }

    fn save(&mut self) -> Result<(), String> {
        self.revision += 1;
        if cfg!(windows) {
            return Ok(());
        }
        let dir = history::dir()?;
        let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut file, self).map_err(|e| e.to_string())?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist(dir.join("time-machine.json"))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn sessions(&self) -> impl DoubleEndedIterator<Item = (usize, &[Change])> {
        let mut index = 0;
        self.changes
            .chunk_by(|a, b| a.session == b.session)
            .map(move |changes| {
                let start = index;
                index += changes.len();
                (start, changes)
            })
            .collect::<Vec<_>>()
            .into_iter()
    }

    pub fn drift(&self, items: &[Item]) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.changes
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(i, c)| {
                if c.undone || !seen.insert(&c.key) || !c.verified {
                    return None;
                }
                (c.item(items)?.switch_state()? == c.before).then_some(i)
            })
            .collect()
    }

    pub fn targets(&self, command: Command, items: &[Item]) -> Vec<usize> {
        match command {
            Command::Repair => self.drift(items),
            Command::Undo(i) if self.changes.get(i).is_some_and(|c| !c.undone) => vec![i],
            Command::Rollback(start) if start < self.changes.len() => {
                let mut seen = HashSet::new();
                let session = self.changes[start].session;
                let mut indices: Vec<_> = self
                    .changes
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take_while(|(_, c)| c.session == session)
                    .filter(|(_, c)| !c.undone && seen.insert(&c.key))
                    .map(|(i, _)| i)
                    .collect();
                indices.reverse();
                indices
            }
            _ => vec![],
        }
    }

    fn record(&mut self, item: &Item, session: u64, repair: bool, before: bool) {
        self.changes.push(Change {
            session,
            time: settings::now(),
            repair,
            title: item.title.to_owned(),
            key: key(item),
            before,
            verified: false,
            undone: false,
        });
    }

    fn mark_undone(&mut self, index: usize) {
        let key = self.changes[index].key.clone();
        for change in &mut self.changes[index..] {
            if change.key == key {
                change.undone = true;
            }
        }
    }
}

fn run(
    command: Command,
    session: u64,
    mut log: Timeline,
    items: Vec<Item>,
) -> Result<ResultSet, String> {
    // Serialize the read, write-ahead snapshot, desktop write and verification across windows.
    let _lock = if cfg!(windows) {
        None
    } else {
        let dir = history::dir()?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if !fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
            return Err("Time Machine needs a regular state directory.".into());
        }
        let lock = fs::File::open(&dir).map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let latest = Timeline::read()?;
        if !matches!(command, Command::Flip(_)) && latest.revision != log.revision {
            return Err("The timeline changed. Refresh before restoring settings.".into());
        }
        log = latest;
        Some(lock)
    };
    let mut errors = Vec::new();
    let mut completed = Vec::new();
    let mut work = Vec::new();
    if let Command::Flip(id) = command {
        let item = items
            .iter()
            .find(|item| item.id == id)
            .ok_or("Switch unavailable.")?;
        work.push((item, !item.switch_state().ok_or("No switch value.")?, None));
    } else {
        for i in log.targets(command, &items) {
            let change = &log.changes[i];
            let Some(item) = change.item(&items) else {
                errors.push(format!("{} is unavailable.", change.title));
                continue;
            };
            if command == Command::Repair {
                work.push((item, !change.before, None));
            } else {
                work.push((item, change.before, Some(i)));
            }
        }
    }
    for (item, target, undo) in work {
        let Some(before) = item
            .live_switch()
            .filter(|v| Some(*v) == item.switch_state())
        else {
            errors.push(format!("Refresh and check {} again.", item.title));
            continue;
        };
        if before != target {
            if undo.is_none() {
                log.record(item, session, command == Command::Repair, before);
                log.save()?;
            }
            if !cfg!(windows)
                && let Err(error) = cli::inspect(&item.step)
            {
                errors.push(format!("{}: {error}", item.title));
                continue;
            }
        }
        if let Some(i) = undo {
            log.mark_undone(i);
        } else if let Some(last) = log.changes.last_mut() {
            last.verified = true;
        }
        completed.push((item.id, target));
        log.save()?;
    }
    Ok(ResultSet {
        log,
        completed,
        errors,
    })
}

impl Machine {
    pub fn reload(&mut self) {
        if cfg!(windows) {
            return;
        }
        match Timeline::read() {
            Ok(log) => {
                self.log = log;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    #[cfg(windows)]
    pub fn sample(&mut self, items: &[Item]) {
        for (i, item) in items
            .iter()
            .filter(|item| item.switch_state().is_some())
            .take(4)
            .enumerate()
        {
            let live = item.switch_state().unwrap();
            self.log.record(
                item,
                1 + i as u64 / 2,
                false,
                if i == 0 { live } else { !live },
            );
            let c = self.log.changes.last_mut().unwrap();
            c.verified = true;
            c.time = c.time.saturating_sub(if i < 2 { 86400 } else { 3600 });
        }
        self.expanded = Some(2);
    }
}

impl App {
    pub(super) fn machine_action(&mut self, command: Command) -> Task<Message> {
        match command {
            Command::Expand(i) => {
                self.machine.expanded = (self.machine.expanded != Some(i)).then_some(i);
                Task::none()
            }
            Command::Export => self.export_environment(),
            Command::Flip(_) => self.run_machine(command),
            _ => {
                if !self.running.is_empty() {
                    return self.notify(
                        "Time Machine",
                        Err("Wait for the current tasks to finish.".into()),
                    );
                }
                if !self.machine.log.targets(command, &self.items).is_empty() {
                    self.detail = Some(Detail::Restore(command));
                    self.focus = Some(Action::Back);
                }
                operation::focus("no-input")
            }
        }
    }

    pub(super) fn run_machine(&mut self, command: Command) -> Task<Message> {
        let flip = if let Command::Flip(id) = command {
            Some(id)
        } else {
            None
        };
        if let Some(id) = flip {
            self.running.push(id);
        } else {
            self.busy = Some("Restoring settings...");
            self.machine.session = 0;
        }
        let session = if flip.is_none() {
            session_id()
        } else {
            if self.machine.session == 0 {
                self.machine.session = session_id();
            }
            self.machine.session
        };
        let items = self
            .items
            .iter()
            .filter(|i| i.switch_state().is_some() && flip.is_none_or(|id| id == i.id))
            .cloned()
            .collect();
        let log = if flip.is_some() && !cfg!(windows) {
            Timeline::default()
        } else {
            self.machine.log.clone()
        };
        if cfg!(windows) {
            return self.finish_machine(command, run(command, session, log, items));
        }
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || run(command, session, log, items))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r)
            },
            move |result| Message::Machine(command, result),
        )
    }

    pub(super) fn finish_machine(
        &mut self,
        command: Command,
        result: Result<ResultSet, String>,
    ) -> Task<Message> {
        let mut done = Vec::new();
        let feedback = match result {
            Ok(outcome) => {
                if outcome.log.revision >= self.machine.log.revision {
                    self.machine.log = outcome.log;
                    self.machine.error = None;
                }
                done = outcome.completed;
                if outcome.errors.is_empty() {
                    Ok(format!("Settings updated: {}", done.len()))
                } else {
                    Err(format!(
                        "Settings updated: {}\n{}",
                        done.len(),
                        outcome.errors.join("\n")
                    ))
                }
            }
            Err(error) => {
                self.machine.error = Some(error.clone());
                Err(error)
            }
        };
        if let Command::Flip(id) = command {
            return self.finish_inline(id, feedback);
        }
        self.busy = None;
        self.detail = None;
        for (id, value) in done {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                item.set_switch_state(!value);
                inline::record_tweak(&mut self.prefs, &mut self.hyprland, &mut self.changed, item);
                item.set_switch_state(value);
                if id == "animations" {
                    self.desktop_motion = value;
                }
                if !self
                    .machine
                    .log
                    .changes
                    .iter()
                    .any(|c| !c.undone && c.key == key(item))
                {
                    self.prefs
                        .tracked
                        .remove(&format!("{}/{}", item.step.program, id));
                }
            }
        }
        self.drift = Some(self.prefs.compare(&self.items));
        self.save_preferences();
        self.notify("Time Machine", feedback)
    }

    fn export_environment(&mut self) -> Task<Message> {
        let switches: std::collections::BTreeMap<_, _> = self
            .items
            .iter()
            .filter_map(|item| item.switch_state().map(|value| (item.id, value)))
            .collect();
        let data = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "distribution": self.system.distro,
            "kernel": self.system.kernel, "desktop": self.system.desktop,
            "architecture": std::env::consts::ARCH, "switches": switches
        });
        if cfg!(windows) {
            return Task::batch([
                iced::clipboard::write(data.to_string()),
                self.notify("Time Machine", Ok("Sample report copied.".into())),
            ]);
        }
        let result = (|| -> io::Result<String> {
            let dir = settings::data_dir()?;
            fs::create_dir_all(&dir)?;
            let path = dir.join("environment-report.json");
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer_pretty(&mut file, &data)?;
            file.persist(&path)?;
            Ok(format!("Report saved to {}", path.display()))
        })();
        self.notify("Time Machine", result.map_err(|e| e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Mode, Page, Step};

    fn switch(id: Id) -> Item {
        Item {
            id,
            title: id,
            group: "Desktop",
            page: Page::Tweaks,
            detail: String::new(),
            installed: false,
            step: Step {
                mode: Mode::Tweak,
                program: "gsettings",
                args: vec!["set", "sample", id, "true"],
            },
        }
    }

    #[test]
    fn earlier_undo_includes_later_writes_only_for_the_same_setting() {
        let mut log = Timeline::default();
        let items = [switch("one"), switch("two")];
        for (session, index, before) in [
            (1, 0, false),
            (1, 1, false),
            (1, 0, true),
            (2, 1, true),
            (2, 0, false),
        ] {
            log.record(&items[index], session, false, before);
            log.changes.last_mut().unwrap().verified = true;
        }
        assert_eq!(log.targets(Command::Rollback(0), &items), [1, 0]);
        assert_eq!(log.drift(&items), [4]);
        log.mark_undone(0);
        assert!(log.drift(&items).is_empty());
        assert_eq!(log.targets(Command::Rollback(3), &items), [3]);
        assert_eq!(log.targets(Command::Rollback(0), &items), [1]);
        assert!(log.targets(Command::Undo(4), &items).is_empty());
    }

    #[test]
    fn unknown_targets_and_unverified_writes_are_not_reapplied() {
        let mut item = switch("one");
        let mut log = Timeline::default();
        log.record(&item, 1, false, false);
        assert!(log.drift(std::slice::from_ref(&item)).is_empty());
        log.changes[0].verified = true;
        item.step.args[1] = "different-schema";
        assert!(log.drift(&[item]).is_empty());
        assert!(log.targets(Command::Rollback(42), &[]).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "Requires Plasma, Dolphin, a private D-Bus session and a disposable profile"]
    fn plasma_time_machine_round_trip() {
        let home = std::env::var("LINUXCRAFT_TEST_HOME").unwrap();
        assert!(home.starts_with("/tmp/linuxcraft-test-"));
        assert_eq!(std::env::var("HOME").unwrap(), home);
        assert_eq!(
            std::env::var("XDG_CONFIG_HOME").unwrap(),
            format!("{home}/.config")
        );
        assert_eq!(
            history::dir().unwrap(),
            std::path::PathBuf::from(&home).join(".local/state/linuxcraft")
        );
        let system = crate::system::System {
            desktop: "KDE".into(),
            ..Default::default()
        };
        let mut item = crate::catalog::catalog(&system)
            .into_iter()
            .find(|i| i.id == "edit-path")
            .unwrap();
        let before = item.live_switch().unwrap();
        let flip = run(
            Command::Flip(item.id),
            1,
            Timeline::default(),
            vec![item.clone()],
        )
        .unwrap();
        assert!(flip.errors.is_empty(), "{:?}", flip.errors);
        assert_eq!(item.live_switch(), Some(!before));
        item.set_switch_state(!before);
        let saved = Timeline::read().unwrap();
        let start = saved.changes.len() - 1;
        assert!(saved.changes[start].verified);
        let undo = run(Command::Undo(start), 2, saved, vec![item.clone()]).unwrap();
        assert!(undo.errors.is_empty(), "{:?}", undo.errors);
        assert_eq!(item.live_switch(), Some(before));
        assert!(Timeline::read().unwrap().changes[start].undone);
    }
}
