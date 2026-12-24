// Made by Nordan
use super::{App, Id, Item, Message, Mode, Preferences, Step, cli, history, plan};
use iced::{Task, clipboard};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub(super) enum Event {
    Dismiss,
    Copy,
    Expand,
    Expire(Instant),
    Frame(Instant),
}

pub(super) struct Notice {
    pub title: Id,
    pub body: String,
    pub failed: bool,
    pub expanded: bool,
    pub copied: bool,
    pub long: bool,
    started: Instant,
    closing: Option<(Instant, f32)>,
    pub visibility: f32,
}

impl Notice {
    pub(super) fn animating(&self) -> bool {
        self.closing.is_some() || self.visibility < 1.
    }

    fn advance(&mut self, now: Instant) {
        let ease = |start, duration: f32| {
            let t = now.saturating_duration_since(start).as_secs_f32() / duration;
            1. - (1. - t.clamp(0., 1.)).powi(3)
        };
        self.visibility = match self.closing {
            Some((start, from)) => from * (1. - ease(start, 0.145)),
            None => ease(self.started, 0.210),
        };
    }
}

pub(super) fn record_tweak(
    prefs: &mut Preferences,
    hyprland: &mut Vec<Step>,
    changed: &mut Vec<Id>,
    item: &Item,
) -> bool {
    if item.step.program == "hyprctl" {
        hyprland.retain(|step| step.args.get(1) != item.step.args.get(1));
        hyprland.push(item.step.clone());
    }
    if !changed.contains(&item.id) {
        changed.push(item.id);
    }
    prefs.record(&item.step, item.id)
}

impl App {
    pub(super) fn notify(&mut self, title: Id, result: Result<String, String>) -> Task<Message> {
        let failed = result.is_err();
        let body = result.unwrap_or_else(|error| error);
        let long = body.lines().count() > 3 || body.len() > 180;
        let started = Instant::now();
        self.notice = Some(Notice {
            title,
            body,
            failed,
            long,
            expanded: false,
            copied: false,
            started,
            closing: None,
            visibility: if self.desktop_motion { 0. } else { 1. },
        });
        if failed || long {
            return Task::none();
        }
        Task::perform(
            async { tokio::time::sleep(Duration::from_secs(8)).await },
            move |_| Message::Notice(Event::Expire(started)),
        )
    }

    pub(super) fn dismiss_notice(&mut self) -> bool {
        let Some(notice) = &mut self.notice else {
            return false;
        };
        if self.desktop_motion && notice.visibility > 0. {
            notice
                .closing
                .get_or_insert((Instant::now(), notice.visibility));
        } else {
            self.notice = None;
        }
        true
    }

    pub(super) fn update_notice(&mut self, event: Event) -> Task<Message> {
        if let Some(notice) = &mut self.notice {
            match event {
                Event::Dismiss => {
                    self.dismiss_notice();
                }
                Event::Expire(started) if started == notice.started => {
                    self.dismiss_notice();
                }
                Event::Expire(_) => (),
                Event::Frame(now) => {
                    notice.advance(now);
                    if notice.closing.is_some() && notice.visibility == 0. {
                        self.notice = None;
                    }
                }
                Event::Expand => notice.expanded = !notice.expanded,
                Event::Copy => {
                    notice.copied = true;
                    return clipboard::write(notice.body.clone());
                }
            }
        }
        Task::none()
    }

    pub(super) fn run_inline(&mut self, id: Id) -> Task<Message> {
        if self.running.contains(&id) || self.busy.is_some() {
            return Task::none();
        }
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return Task::none();
        };
        let Ok(steps) = plan(&self.items, &[id]) else {
            return self.notify(item.title, Err("Refresh the catalog and try again.".into()));
        };
        let [step] = steps.as_slice() else {
            return Task::none();
        };
        if step.mode != Mode::Inspect && item.switch_state().is_none() {
            return Task::none();
        }
        if item.switch_state().is_some() {
            return self.machine_action(super::time_machine::Command::Flip(id));
        }
        self.running.push(id);
        #[cfg(windows)]
        if self.preview {
            let result = self.sample_check(id);
            return self.finish_inline(id, Ok(result));
        }
        let step = step.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || cli::inspect(&step))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            },
            move |result| Message::Ran(id, result),
        )
    }

    pub(super) fn finish_inline(
        &mut self,
        id: Id,
        result: Result<String, String>,
    ) -> Task<Message> {
        self.running.retain(|&running| running != id);
        let mut tasks = Vec::new();
        if !cfg!(windows) && self.prefs.history {
            let outcome = if result.is_ok() { "ok" } else { "failed" };
            if let Err(error) = history::record(&[id], outcome) {
                tasks.push(self.notify("History unavailable", Err(error.to_string())));
            }
        }
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            let title = item.title;
            if let Some(on) = item.switch_state()
                && result.is_ok()
            {
                // cli::inspect has written and read back this exact value. Keep the
                // next command in sync without rediscovering the whole desktop.
                let save =
                    record_tweak(&mut self.prefs, &mut self.hyprland, &mut self.changed, item);
                item.set_switch_state(!on);
                if id == "animations" {
                    self.desktop_motion = !on;
                }
                if self.drift.is_some() {
                    self.drift = Some(self.prefs.compare(&self.items));
                }
                if save {
                    self.save_preferences();
                }
            } else {
                tasks.push(self.notify(title, result));
            }
        }
        if self.refresh_pending && self.running.is_empty() {
            tasks.push(self.refresh());
        }
        Task::batch(tasks)
    }
}
