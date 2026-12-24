// Made by Nordan
use crate::cli;
use sha2::{Digest, Sha256};
use std::io::{self, IsTerminal};

mod aur;
mod bootloader;
mod browser;
mod crypttab;
mod feedback;
mod firejail;
mod mok;
mod presets;
mod reinstall;
mod rules;
mod sandbox;
mod shortcuts;
mod snapshot;
mod sources;
mod ssh;
mod unit;
mod wine;

pub struct Operation {
    pub id: &'static str,
    preview: fn(&str) -> Result<String, String>,
    apply: fn(&str) -> Result<(), String>,
}

pub static ACTIONS: &[Operation] = &[
    Operation {
        id: "aur-build",
        preview: aur::preview,
        apply: aur::apply,
    },
    Operation {
        id: "source-setup",
        preview: sources::preview,
        apply: sources::apply,
    },
    Operation {
        id: "reinstall-native",
        preview: reinstall::preview,
        apply: reinstall::apply,
    },
    Operation {
        id: "broken-shortcut",
        preview: shortcuts::preview,
        apply: shortcuts::apply,
    },
    Operation {
        id: "snapshot-boot",
        preview: snapshot::preview,
        apply: snapshot::apply,
    },
    Operation {
        id: "hypr-rule",
        preview: rules::preview,
        apply: rules::apply,
    },
    Operation {
        id: "hypr-preset",
        preview: presets::preview,
        apply: presets::apply,
    },
    Operation {
        id: "wine-session",
        preview: wine::preview,
        apply: wine::apply,
    },
    Operation {
        id: "ssh-setup",
        preview: ssh::preview,
        apply: ssh::apply,
    },
    Operation {
        id: "mok-import",
        preview: mok::preview,
        apply: mok::apply,
    },
    Operation {
        id: "tpm-boot",
        preview: crypttab::preview,
        apply: crypttab::apply,
    },
    Operation {
        id: "firefox-hardening",
        preview: browser::preview,
        apply: browser::apply,
    },
    Operation {
        id: "firejail-profile",
        preview: firejail::preview,
        apply: firejail::apply,
    },
    Operation {
        id: "app-sandbox",
        preview: sandbox::preview,
        apply: sandbox::apply,
    },
    Operation {
        id: "service-create",
        preview: unit::preview,
        apply: unit::apply,
    },
    Operation {
        id: "bootloader-repair",
        preview: bootloader::preview,
        apply: bootloader::apply,
    },
    Operation {
        id: "input-policy",
        preview: feedback::preview,
        apply: feedback::apply,
    },
];

pub fn find(id: &str) -> Option<&'static Operation> {
    ACTIONS.iter().find(|action| action.id == id)
}

pub fn listing(id: &str, input: &str) -> Option<fn() -> Result<String, String>> {
    if input != "list" {
        return None;
    }
    match id {
        "broken-shortcut" => Some(shortcuts::list),
        "snapshot-boot" => Some(snapshot::list),
        "wine-session" => Some(wine::list),
        "firefox-hardening" => Some(browser::list),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Review {
    pub id: &'static str,
    pub input: String,
    pub description: String,
}

impl Review {
    pub fn digest(&self) -> String {
        let mut hash = Sha256::new();
        for field in [self.id, &self.input, &self.description] {
            hash.update(field.as_bytes());
            hash.update([0]);
        }
        format!("{:x}", hash.finalize())
    }
}

fn safe_text(text: &str) -> bool {
    !text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\n' | '\t'))
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    })
}

impl Operation {
    pub fn review(&self, input: &str) -> Result<Review, String> {
        if input.is_empty()
            || input.len() > 2048
            || input.chars().any(char::is_control)
            || !safe_text(input)
        {
            return Err("Enter a single line of up to 2048 bytes.".into());
        }
        let description = (self.preview)(input)?;
        if description.trim().is_empty()
            || !safe_text(&description)
            || description.len() > 256 * 1024
        {
            return Err("The review is empty, unsafe to display or too long.".into());
        }
        Ok(Review {
            id: self.id,
            input: input.to_owned(),
            description: description
                .strip_prefix("High risk. ")
                .unwrap_or(&description)
                .to_owned(),
        })
    }
    fn checked(&self, input: &str, digest: &str) -> Result<Review, String> {
        let review = self.review(input)?;
        if review.digest() != digest {
            return Err("The task changed after review. Review it again.".into());
        }
        Ok(review)
    }
}

pub fn run(id: &str, input: &str, digest: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    let task = find(id).ok_or("Unknown advanced task.")?;
    let review = task.checked(input, digest)?;
    println!("HIGH RISK - {id}\n{}\n", review.description);
    if cli::prompt("Type APPLY to continue > ")?.as_deref() != Some("APPLY") {
        return Err(cli::CANCELLED.into());
    }
    if id == "wine-session"
        && input.trim().starts_with("force ")
        && cli::prompt("All unsaved work in this prefix may be lost. Type FORCE to continue > ")?
            .as_deref()
            != Some("FORCE")
    {
        return Err(cli::CANCELLED.into());
    }
    task.checked(input, digest)?;
    (task.apply)(input)?;
    println!("Task completed. Check the result before continuing.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn approval_binds_task_input_and_current_preview() {
        let mut op = Operation {
            id: "demo",
            preview: |_| Ok("first".into()),
            apply: |_| panic!(),
        };
        let approval = op.review("one").unwrap().digest();
        assert!(op.checked("one", &approval).is_ok());
        assert!(op.checked("two", &approval).is_err());
        op.id = "other";
        assert!(op.checked("one", &approval).is_err());
        op.id = "demo";
        op.preview = |_| Ok("changed".into());
        assert!(op.checked("one", &approval).is_err());
        for input in ["", "a\nb", "\u{202e}exe", "\u{1b}"] {
            assert!(op.review(input).is_err());
        }
        assert!(find("custom-command").is_none());
    }
}
