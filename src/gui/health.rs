// Made by Nordan
use crate::system::{System, usage};
use std::{path::Path, process::Command};

pub(super) fn report() -> String {
    let system = System::detect();
    let failed = Command::new("systemctl")
        .args(["--failed", "--no-pager", "--no-legend", "--plain"])
        .output()
        .ok()
        .filter(|result| result.status.success())
        .map(|result| {
            String::from_utf8_lossy(&result.stdout)
                .lines()
                .filter(|s| !s.trim().is_empty())
                .count()
        });
    summarize(&system, failed, Path::new("/run/reboot-required").exists())
}

fn summarize(system: &System, failed: Option<usize>, reboot: bool) -> String {
    let mut notes = Vec::new();
    let high_usage = |values: Option<(u64, u64)>| {
        values.is_some_and(|(used, total)| {
            total > 0 && u128::from(used) * 10 >= u128::from(total) * 9
        })
    };
    if high_usage(system.disk) {
        notes.push("At least 90% of the root filesystem is in use. Check Disk usage and Package cache under Storage.");
    }
    if high_usage(system.memory) {
        notes.push("At most 10% of memory is available. Check Memory and swap under Diagnostics.");
    }
    if failed.is_some_and(|n| n > 0) {
        notes.push("Open Failed services in Diagnostics to see which units need attention.");
    }
    if reboot {
        notes.push("The system requested a restart. Save your work and restart when ready.");
    }
    if let Some(packages) = &system.packages {
        if packages.contains("tlp") && packages.contains("power-profiles-daemon") {
            notes.push(
                "TLP and power-profiles-daemon are both installed. Check which tool manages power.",
            );
        }
        if packages.contains("ufw") && packages.contains("firewalld") {
            notes.push("UFW and firewalld are both installed. Check which firewall is active.");
        }
    }
    if notes.is_empty() {
        notes.push("No warnings from the available checks.");
    }
    format!(
        "Root filesystem   {}\nMemory            {}\nFailed units      {}\nRestart marker    {}\nPackage check     {}\n\n{}",
        usage(system.disk),
        usage(system.memory),
        failed.map_or_else(|| "Unavailable".into(), |count| count.to_string()),
        if reboot { "Present" } else { "Not found" },
        if system.packages.is_some() {
            "Completed"
        } else {
            "Unavailable"
        },
        notes.join("\n\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omits_host_and_distinguishes_unavailable_results_from_zero() {
        let system = System {
            hostname: "private-name".into(),
            disk: Some((90, 100)),
            memory: Some((0, 0)),
            packages: Some(["tlp".into(), "power-profiles-daemon".into()].into()),
            ..System::default()
        };
        let report = summarize(&system, None, true);
        assert!(report.contains("90%"));
        assert!(report.contains("Failed units      Unavailable"));
        assert!(report.contains("restart"));
        assert!(report.contains("TLP"));
        assert!(!report.contains("Memory and swap"));
        assert!(!report.contains("private-name"));
        assert!(!system.report_for_sharing().contains("private-name"));
        assert!(system.report().contains("private-name"));
    }
}
