// Made by Nordan
use super::{Item, Mode, Page, Step, available};
use std::process::Command;

fn active(service: &str) -> bool {
    Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", service])
        .output()
        .is_ok_and(|s| s.status.success())
}

// Keep this a runtime setting on kernels that expose the x86 split-lock knob.
fn split_lock(current: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match current.trim() {
        "1" => Some((
            "Pause split-lock penalties",
            "High risk. This affects all CPUs until you restore the setting or restart. A game using split locks can stall other programs. Use only on a private PC. Refresh after testing to restore protection.",
            "kernel.split_lock_mitigate=0",
        )),
        "0" => Some((
            "Restore split-lock protection",
            "Restore the kernel delay for software that uses split locks. Some games may slow down.",
            "kernel.split_lock_mitigate=1",
        )),
        _ => None,
    }
}

pub(super) fn add(items: &mut Vec<Item>) {
    let mut add = |page, group, id, title, detail: &str, mode, program, args| {
        if available(program) {
            items.push(Item {
                id,
                title,
                group,
                page,
                detail: detail.into(),
                installed: false,
                step: Step {
                    mode,
                    program,
                    args,
                },
            });
        }
    };
    if available("systemctl") {
        if active("pipewire.service") {
            let mut args = vec!["--user", "restart", "pipewire.service"];
            for unit in ["pipewire-pulse.service", "wireplumber.service"] {
                if active(unit) {
                    args.push(unit);
                }
            }
            add(
                Page::Tweaks,
                "Audio",
                "restart-pipewire",
                "Restart PipeWire",
                "Interrupts audio, screen sharing and calls in this session.",
                Mode::Interactive,
                "systemctl",
                args,
            );
        }
        if std::path::Path::new("/sys/firmware/efi").is_dir()
            && Command::new("bootctl")
                .arg("reboot-to-firmware")
                .output()
                .is_ok_and(|o| {
                    o.status.success() && matches!(o.stdout.trim_ascii(), b"yes" | b"no")
                })
        {
            add(
                Page::Tweaks,
                "Session",
                "reboot-firmware",
                "Restart into UEFI settings",
                "High risk. Restarts the computer immediately. Save your work first.",
                Mode::Interactive,
                "systemctl",
                vec!["reboot", "--firmware-setup"],
            );
        }
        add(
            Page::Tweaks,
            "Session",
            "user-unit",
            "Create or edit a user service",
            "Opens linuxcraft-local.service in your editor. Review existing contents. The service stays inactive until you start it.",
            Mode::Interactive,
            "systemctl",
            vec![
                "--user",
                "edit",
                "--force",
                "--full",
                "linuxcraft-local.service",
            ],
        );
    }
    if std::path::Path::new("/proc/sys/kernel/sysrq").is_file() {
        if available("sysctl") {
            add(
                Page::Tweaks,
                "Kernel",
                "sysrq-sync",
                "Limit Magic SysRq to disk sync",
                "High risk. Allows emergency disk sync from the keyboard and disables other SysRq shortcuts until restart.",
                Mode::Interactive,
                "sudo",
                vec!["sysctl", "kernel.sysrq=16"],
            );
        }
        add(
            Page::Diagnostics,
            "System",
            "sysrq-state",
            "Magic SysRq settings",
            "Read the kernel emergency key mask.",
            Mode::Inspect,
            "sysctl",
            vec!["kernel.sysrq"],
        );
    }
    add(
        Page::Diagnostics,
        "System",
        "cpu-protections",
        "CPU mitigations",
        "Review vulnerability and mitigation status. Disabling protection can expose private data.",
        Mode::Inspect,
        "lscpu",
        vec![],
    );
    if std::path::Path::new("/etc/sudoers").is_file() && available("visudo") {
        add(
            Page::Tweaks,
            "Session",
            "sudo-feedback",
            "Edit sudo password feedback",
            "High risk. Review pwfeedback in visudo. Incorrect sudo rules can block administrator access.",
            Mode::Interactive,
            "sudo",
            vec!["visudo"],
        );
    }
    if available("sysctl")
        && std::env::var_os("SSH_CONNECTION").is_none()
        && let Ok(current) = std::fs::read_to_string("/proc/sys/kernel/split_lock_mitigate")
        && let Some((title, detail, setting)) = split_lock(&current)
    {
        add(
            Page::Tweaks,
            "Processor",
            "split-lock",
            title,
            detail,
            Mode::Interactive,
            "sudo",
            vec!["sysctl", "-w", setting],
        );
    }
    if available("journalctl") {
        add(
            Page::Storage,
            "Logs",
            "journal-rotate",
            "Start fresh system journals",
            "High risk. Closes the current journal files and starts new ones. Existing archives remain subject to the system retention policy.",
            Mode::Interactive,
            "sudo",
            vec!["journalctl", "--rotate"],
        );
        add(
            Page::Storage,
            "Logs",
            "journal-retention",
            "Remove archived journals older than 30 days",
            "High risk. Permanently deletes archived system logs beyond the retention period.",
            Mode::Interactive,
            "sudo",
            vec!["journalctl", "--vacuum-time=30d"],
        );
    }
    if std::path::Path::new("/etc/logrotate.conf").is_file()
        && (available("logrotate") || std::path::Path::new("/usr/sbin/logrotate").is_file())
    {
        add(
            Page::Storage,
            "Logs",
            "logrotate-preview",
            "Check system log rotation",
            "Simulate rotation of configured logs. Review the retention rules and hooks before rotating.",
            Mode::Interactive,
            "sudo",
            vec!["logrotate", "--debug", "--force", "/etc/logrotate.conf"],
        );
        add(
            Page::Storage,
            "Logs",
            "logrotate-now",
            "Rotate configured system logs",
            "High risk. Runs the system log rotation rules, including service hooks and expiry of old archives. Check the rotation preview first.",
            Mode::Interactive,
            "sudo",
            vec!["logrotate", "--force", "/etc/logrotate.conf"],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_lock_is_reversible_and_rejects_unknown_kernel_values() {
        assert!(split_lock("1\n").unwrap().1.starts_with("High risk."));
        assert_eq!(split_lock("0").unwrap().2, "kernel.split_lock_mitigate=1");
        for value in ["", "2", "off", "1 0"] {
            assert!(split_lock(value).is_none());
        }
    }
}
