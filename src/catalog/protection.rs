// Made by Nordan
use super::{Item, Manager, Mode, Page, Step, System, available};
use std::path::Path;

type Name = &'static str;
// Condition, group, task ID, title, detail, mode, program and arguments.
type Task = (bool, Name, Name, Name, Name, Mode, Name, &'static [Name]);

const CHECKS: Name = "Security checks";
const SETTINGS: Name = "Security settings";
const HOSTS_BACKUP: Name = "/etc/hosts.linuxcraft-backup";
const LYNIS_REPORT: Name = "/var/log/lynis-report.dat";
const FIREFOX_POLICY: Name = "/etc/firefox/policies/policies.json";
const CPU_FLAWS: Name = "/sys/devices/system/cpu/vulnerabilities";

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    let remote = ["SSH_CONNECTION", "SSH_TTY"]
        .iter()
        .any(|key| std::env::var_os(key).is_some());
    let apparmor = std::fs::read_to_string("/sys/module/apparmor/parameters/enabled")
        .is_ok_and(|value| value.trim() == "Y");
    let host = Host {
        remote,
        apparmor,
        on_path: &available,
        exists: &|path| Path::new(path).exists(),
    };
    items.extend(tasks(system, &host));
}

struct Host<'a> {
    remote: bool,
    apparmor: bool,
    on_path: &'a dyn Fn(&str) -> bool,
    exists: &'a dyn Fn(&str) -> bool,
}

impl Host<'_> {
    // Debian leaves /usr/sbin out of a user's PATH, while sudo can still find its tools.
    fn admin(&self, program: &str) -> bool {
        (self.on_path)(program) || (self.exists)(&format!("/usr/sbin/{program}"))
    }
}

// Testing and unstable share one release name, so only stable releases get a suite.
fn debsecan(system: &System) -> &'static [Name] {
    if system.distro.contains("(trixie)") {
        &["--suite", "trixie", "--only-fixed"]
    } else if system.distro.contains("(bookworm)") {
        &["--suite", "bookworm", "--only-fixed"]
    } else {
        &[]
    }
}

fn tasks(system: &System, host: &Host) -> Vec<Item> {
    use Mode::{Inspect, Interactive};
    let (on_path, exists) = (host.on_path, host.exists);
    let ufw = host.admin("ufw");
    let firewalld = host.admin("firewall-cmd");
    // A new policy could cut off the current SSH session or compete with a second firewall.
    let change_firewall = !host.remote && ufw != firewalld;
    let sshd = host.admin("sshd");
    let network_manager = exists("/run/NetworkManager");
    let apt = system.manager == Some(Manager::Apt);
    let debian = apt && system.distro.contains("Debian");
    let ssh_stop: &'static [Name] = match system.manager {
        Some(Manager::Apt) => &["systemctl", "disable", "--now", "ssh.service", "ssh.socket"],
        Some(Manager::Dnf) => &[
            "systemctl",
            "disable",
            "--now",
            "sshd.service",
            "sshd.socket",
        ],
        _ => &["systemctl", "disable", "--now", "sshd.service"],
    };

    #[rustfmt::skip]
    let rows: &[Task] = &[
        // F172: hosts file
        (true, CHECKS, "hosts-entries", "Hosts file entries", "List the /etc/hosts entries that the resolver accepts. A missing line can mean a typo. IPv6 addresses are left out, except that ::1 appears as 127.0.0.1.", Inspect, "getent", &["-s", "files", "hosts"]),
        (true, SETTINGS, "hosts-backup", "Back up the hosts file", "Copy /etc/hosts to /etc/hosts.linuxcraft-backup. Earlier backups are kept with a number. LinuxCraft does not delete these copies.", Interactive, "sudo", &["cp", "-p", "--backup=numbered", "/etc/hosts", HOSTS_BACKUP]),
        (true, SETTINGS, "hosts-edit", "Edit the hosts file", "Open /etc/hosts in your terminal editor. To block a domain, point it to 0.0.0.0. Each subdomain needs its own entry. A wrong entry can make a site or this computer's own name unreachable. Back up the file first.", Interactive, "sudoedit", &["/etc/hosts"]),
        (exists(HOSTS_BACKUP), SETTINGS, "hosts-restore", "Restore the hosts file", "Overwrite /etc/hosts with the latest LinuxCraft backup. Entries added since that backup are lost.", Interactive, "sudo", &["cp", "-p", HOSTS_BACKUP, "/etc/hosts"]),

        // F173: domain blocking
        (host.admin("hblock") && exists(HOSTS_BACKUP), SETTINGS, "hblock", "Block ad and malware domains", "Run hBlock to download third-party lists and replace /etc/hosts. Your own entries are lost unless hBlock is set up to keep them. Some sites and apps can stop working. Restore the hosts file to undo this.", Interactive, "sudo", &["hblock"]),
        (true, SETTINGS, "opensnitch-rules", "OpenSnitch rules", "Open OpenSnitch to manage domain lists and outbound rules. Rules apply while its daemon runs and can cut off apps or updates.", Interactive, "opensnitch-ui", &[]),

        // F175: desktop firewall
        (ufw, CHECKS, "ufw-rules", "UFW policy and rules", "Read-only. Show whether UFW is active, its default policies and its rules.", Interactive, "sudo", &["ufw", "status", "verbose"]),
        (firewalld, CHECKS, "firewalld-public", "Public firewall zone", "Show the services and ports open in the public zone. firewalld must be running.", Inspect, "firewall-cmd", &["--info-zone=public"]),
        (change_firewall && ufw, SETTINGS, "ufw-deny", "Block incoming connections with UFW", "Set the default incoming policy to deny. Existing allow rules stay. File sharing, casting and SSH from other devices need their own rules. Takes effect when UFW is active.", Interactive, "sudo", &["ufw", "default", "deny", "incoming"]),
        (change_firewall && ufw, SETTINGS, "ufw-enable", "Turn on UFW", "Start filtering now and at every boot with the current rules. Check the policy and rules first. Undo with sudo ufw disable.", Interactive, "sudo", &["ufw", "enable"]),
        (change_firewall && firewalld, SETTINGS, "firewalld-enable", "Turn on firewalld", "Start filtering now and at every boot with the current zones. Services outside the allowed list become unreachable from other devices.", Interactive, "sudo", &["systemctl", "enable", "--now", "firewalld.service"]),
        (change_firewall && firewalld, SETTINGS, "firewalld-zone", "Use the public firewall zone", "Make public the default zone now and after restarts. Its stock rules accept SSH and DHCPv6 replies. Check the zone for local changes first. Interfaces assigned to another zone stay there. Sharing and casting can stop working.", Interactive, "sudo", &["firewall-cmd", "--set-default-zone=public"]),

        // F177: SSH server and keys
        (sshd, CHECKS, "ssh-service", "SSH server status", "Check whether this computer accepts SSH connections now or at startup.", Inspect, "systemctl", if apt { &["show", "ssh.service", "ssh.socket", "-p", "Id,ActiveState,LoadState,UnitFileState", "--no-pager"] } else { &["show", "sshd.service", "sshd.socket", "-p", "Id,ActiveState,LoadState,UnitFileState", "--no-pager"] }),
        (sshd, CHECKS, "ssh-config", "SSH server configuration", "Read-only. Validate the server configuration and print the effective options. Look for passwordauthentication and permitrootlogin. Match blocks are not applied.", Interactive, "sudo", &["sshd", "-T"]),
        (sshd && !host.remote && system.manager.is_some(), SETTINGS, "ssh-stop", "Turn off the SSH server", "Stop the server now and keep it off after restarts. New SSH connections to this computer will fail. Keys and configuration stay.", Interactive, "sudo", ssh_stop),
        (true, SETTINGS, "ssh-key", "Create an SSH key", "Create an Ed25519 key pair for your account. ssh-keygen asks for a location and passphrase. Set a passphrase. If the file exists, answer no to keep the old key.", Interactive, "ssh-keygen", &["-t", "ed25519"]),

        // F182: security audit
        (host.admin("lynis"), CHECKS, "lynis", "Lynis security audit", "Audit this computer and write a log and report to /var/log. Settings stay unchanged. Lynis can send a DNS query to check for its own updates.", Interactive, "sudo", &["lynis", "audit", "system"]),
        (exists(LYNIS_REPORT), CHECKS, "lynis-report", "Last Lynis findings", "Read-only. List warnings and suggestions from the last Lynis report. The command fails if there are none.", Interactive, "sudo", &["grep", "-F", "-e", "warning[]", "-e", "suggestion[]", LYNIS_REPORT]),
        (true, CHECKS, "service-exposure", "Service sandboxing", "Rate systemd restrictions on running services. A high score means few restrictions. It does not prove a vulnerability.", Inspect, "systemd-analyze", &["security", "--no-pager"]),
        (exists(CPU_FLAWS), CHECKS, "cpu-flaws", "Processor vulnerabilities", "Read the kernel's list of known CPU flaws and active mitigations.", Inspect, "grep", &["-r", ".", CPU_FLAWS]),

        // F183: package advisories. Interactive downloads can be stopped with Ctrl+C.
        (system.manager == Some(Manager::Pacman), CHECKS, "advisories", "Vulnerable Arch packages", "Read-only. Download Arch security advisories and compare them with installed packages on this computer.", Interactive, "arch-audit", &[]),
        (debian, CHECKS, "advisories", "Vulnerable Debian packages", "Read-only. Download Debian vulnerability data and compare it with installed packages on this computer. On Debian 12 and 13, only issues with a fix are listed. Other releases show every known issue.", Interactive, "debsecan", debsecan(system)),
        (apt && !debian, CHECKS, "advisories", "Ubuntu security coverage", "Count installed packages covered by security updates and show pending ones.", Inspect, "pro", &["security-status"]),
        (system.manager == Some(Manager::Dnf), CHECKS, "advisories", "Security advisories for installed packages", "List pending security advisories from cached DNF metadata. Refresh the metadata first if it is old.", Inspect, "dnf", &["--cacheonly", "updateinfo", "list", "--security"]),

        // F184: malware scanners. Findings also produce a failing exit status.
        (true, CHECKS, "clamav-home", "Scan /home with ClamAV", "Look for known malware in files your account can read. Nothing is removed. This can take hours. Status 1 means a match and status 2 means an error, including unreadable files. Update the ClamAV database first.", Interactive, "clamscan", &["--infected", "--recursive", "--cross-fs=no", "/home"]),
        (host.admin("rkhunter"), CHECKS, "rkhunter", "Rootkit check", "Run rkhunter and write its log. Settings stay unchanged. Package updates and custom settings often cause false alarms. The command returns an error if it reports any warning.", Interactive, "sudo", &["rkhunter", "--check"]),

        // F187: NetworkManager connectivity check
        (network_manager, CHECKS, "connectivity", "Connectivity check setting", "Show whether the check is available and enabled, then the address it contacts.", Inspect, "busctl", &["get-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "ConnectivityCheckAvailable", "ConnectivityCheckEnabled", "ConnectivityCheckUri"]),
        (network_manager, SETTINGS, "connectivity-off", "Turn off connectivity checks", "Stop NetworkManager from contacting its test address. Sign-in pages on public Wi-Fi may no longer open by themselves. The setting stays after a restart.", Interactive, "busctl", &["set-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "ConnectivityCheckEnabled", "b", "false"]),
        (network_manager, SETTINGS, "connectivity-on", "Turn on connectivity checks", "Let NetworkManager contact its test address to detect limited access and public Wi-Fi sign-in pages. That server sees your IP address. The setting stays after a restart.", Interactive, "busctl", &["set-property", "org.freedesktop.NetworkManager", "/org/freedesktop/NetworkManager", "org.freedesktop.NetworkManager", "ConnectivityCheckEnabled", "b", "true"]),

        // F188: browser privacy and policies
        (true, SETTINGS, "firefox-privacy", "Firefox privacy settings", "Open tracking protection, HTTPS-only mode and permissions in Firefox. Strict settings can break some sites.", Interactive, "firefox", &["about:preferences#privacy"]),
        (!on_path("firefox"), SETTINGS, "firefox-privacy", "Firefox privacy settings", "Open tracking protection, HTTPS-only mode and permissions in Firefox. Strict settings can break some sites.", Interactive, "firefox-esr", &["about:preferences#privacy"]),
        (exists(FIREFOX_POLICY), CHECKS, "firefox-policy", "Firefox system policies", "Read the policies that apply to all Firefox users on this computer.", Inspect, "cat", &[FIREFOX_POLICY]),
        (exists("/etc/firefox/policies"), SETTINGS, "firefox-policy-edit", "Edit Firefox system policies", "Open policies.json in your terminal editor. Policies affect every user and can lock settings. Invalid JSON disables them. Check about:policies after restarting Firefox.", Interactive, "sudoedit", &[FIREFOX_POLICY]),
        (exists("/etc/chromium/policies/managed"), CHECKS, "chromium-policy", "Chromium system policies", "Read managed policies for all Chromium users. The command fails if the folder has no policies.", Inspect, "grep", &["-r", ".", "/etc/chromium/policies/managed"]),
        (exists("/etc/opt/chrome/policies/managed"), CHECKS, "chrome-policy", "Chrome system policies", "Read managed policies for all Chrome users. The command fails if the folder has no policies.", Inspect, "grep", &["-r", ".", "/etc/opt/chrome/policies/managed"]),

        // F191: sandbox profiles
        (host.apparmor && host.admin("aa-status"), CHECKS, "apparmor", "AppArmor profiles", "Read-only. List loaded profiles and the processes they confine.", Interactive, "sudo", &["aa-status"]),
        (true, CHECKS, "selinux", "SELinux status", "Check the current mode and loaded policy.", Inspect, "sestatus", &[]),
        (true, CHECKS, "firejail-running", "Running Firejail sandboxes", "List apps currently running in Firejail.", Inspect, "firejail", &["--list"]),
        (true, CHECKS, "firejail-links", "Apps set to use Firejail", "List the links that start apps in Firejail by default.", Inspect, "firecfg", &["--list"]),
        (on_path("firecfg"), SETTINGS, "firejail-enable", "Use Firejail for supported apps", "Add links in /usr/local/bin, allow your account to use Firejail and adjust launchers in your home folder. Apps can lose access to files or devices. Firejail is a setuid root program, so a flaw in it can expose the whole system.", Interactive, "sudo", &["firecfg"]),
        (on_path("firecfg"), SETTINGS, "firejail-disable", "Stop using Firejail by default", "Remove the Firejail links. Adjusted launchers and the Firejail user list stay. Running sandboxes continue until you close them.", Interactive, "sudo", &["firecfg", "--clean"]),
    ];

    rows.iter()
        .filter(|row| row.0 && on_path(row.6))
        .map(|&(_, group, id, title, detail, mode, program, args)| Item {
            id,
            page: Page::Diagnostics,
            group,
            title,
            detail: detail.into(),
            installed: false,
            step: Step {
                mode,
                program,
                args: args.to_vec(),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANAGERS: [Option<Manager>; 4] = [
        None,
        Some(Manager::Pacman),
        Some(Manager::Apt),
        Some(Manager::Dnf),
    ];

    fn system(manager: Option<Manager>, distro: &str) -> System {
        System {
            manager,
            distro: distro.into(),
            ..System::default()
        }
    }

    fn build(system: &System, remote: bool, missing: &[&str]) -> Vec<Item> {
        let found = |name: &str| !missing.contains(&name);
        tasks(
            system,
            &Host {
                remote,
                apparmor: true,
                on_path: &found,
                exists: &|path| !missing.iter().any(|name| path.ends_with(name)),
            },
        )
    }

    fn find<'a>(items: &'a [Item], id: &str) -> Option<&'a Item> {
        items.iter().find(|item| item.id == id)
    }

    #[test]
    fn offers_nothing_without_tools() {
        for manager in MANAGERS {
            let host = Host {
                remote: false,
                apparmor: true,
                on_path: &|_| false,
                exists: &|_| true,
            };
            assert!(tasks(&system(manager, "Debian"), &host).is_empty());
        }
    }

    #[test]
    fn ids_are_unique_for_each_system() {
        for manager in MANAGERS {
            for distro in ["Debian GNU/Linux 13 (trixie)", "Ubuntu 26.04 LTS"] {
                for missing in [&["firefox"][..], &[]] {
                    let items = build(&system(manager, distro), false, missing);
                    for (index, item) in items.iter().enumerate() {
                        assert_eq!(item.page, Page::Diagnostics);
                        assert!(
                            !crate::catalog::apps::PACKAGES
                                .iter()
                                .any(|row| row.1 == item.id),
                            "{}",
                            item.id
                        );
                        assert!(find(&items[..index], item.id).is_none(), "{}", item.id);
                    }
                }
            }
        }
    }

    #[test]
    fn viewer_only_runs_known_local_reads() {
        for manager in MANAGERS {
            for item in build(&system(manager, "Ubuntu"), false, &["ufw"]) {
                let args = item.step.args.as_slice();
                let read = match item.step.program {
                    "cat" | "getent" | "sestatus" => true,
                    "grep" => args.starts_with(&["-r", "."]),
                    "systemctl" => args[0] == "show",
                    "systemd-analyze" => args[0] == "security",
                    "firewall-cmd" => args == ["--info-zone=public"],
                    "busctl" => args[0] == "get-property",
                    "dnf" => args.starts_with(&["--cacheonly", "updateinfo", "list"]),
                    "pro" => args == ["security-status"],
                    "firejail" | "firecfg" => args == ["--list"],
                    _ => false,
                };
                assert_eq!(item.step.mode == Mode::Inspect, read, "{}", item.id);
            }
        }
    }

    #[test]
    fn commands_avoid_shells_and_unattended_changes() {
        for manager in MANAGERS {
            for item in build(&system(manager, "Debian"), false, &[]) {
                let step = &item.step;
                for word in std::iter::once(&step.program).chain(&step.args) {
                    assert!(
                        ![
                            "sh", "bash", "env", "pkexec", "-y", "--yes", "--force", "--remove",
                            "--upload"
                        ]
                        .contains(word),
                        "{}",
                        step.line()
                    );
                    assert!(!word.is_empty() && !word.contains(char::is_whitespace));
                }
            }
        }
    }

    #[test]
    fn firewall_changes_need_one_firewall_and_a_local_session() {
        let arch = system(Some(Manager::Pacman), "Arch Linux");
        let changes = [
            "ufw-deny",
            "ufw-enable",
            "firewalld-enable",
            "firewalld-zone",
        ];
        let offered = |remote, missing: &[&str]| {
            let items = build(&arch, remote, missing);
            changes.map(|id| find(&items, id).is_some())
        };
        assert_eq!(
            offered(false, &["firewall-cmd"]),
            [true, true, false, false]
        );
        assert_eq!(offered(false, &["ufw"]), [false, false, true, true]);
        assert_eq!(offered(false, &[]), [false; 4]);
        assert_eq!(offered(true, &["firewall-cmd"]), [false; 4]);
        assert_eq!(offered(true, &["ufw"]), [false; 4]);
        assert!(find(&build(&arch, true, &["firewall-cmd"]), "ufw-rules").is_some());
    }

    #[test]
    fn ssh_server_stops_only_from_a_local_session() {
        for (manager, units) in [
            (Manager::Pacman, &["sshd.service"][..]),
            (Manager::Apt, &["ssh.service", "ssh.socket"]),
            (Manager::Dnf, &["sshd.service", "sshd.socket"]),
        ] {
            let system = system(Some(manager), "");
            let items = build(&system, false, &[]);
            assert_eq!(find(&items, "ssh-stop").unwrap().step.args[3..], *units);
            let items = build(&system, true, &[]);
            assert!(find(&items, "ssh-stop").is_none());
            assert!(find(&items, "ssh-service").is_some());
        }
    }

    #[test]
    fn list_based_blocking_requires_a_hosts_backup() {
        let arch = system(Some(Manager::Pacman), "Arch Linux");
        for id in ["hblock", "hosts-restore"] {
            assert!(find(&build(&arch, false, &[]), id).is_some());
            assert!(find(&build(&arch, false, &["hosts.linuxcraft-backup"]), id).is_none());
        }
    }

    #[test]
    fn finds_admin_tools_outside_the_user_path() {
        let debian = system(Some(Manager::Apt), "Debian GNU/Linux 13 (trixie)");
        let items = tasks(
            &debian,
            &Host {
                remote: false,
                apparmor: false,
                on_path: &|name| name == "sudo",
                exists: &|path| path == "/usr/sbin/ufw",
            },
        );
        assert!(find(&items, "ufw-rules").is_some());
        assert!(find(&items, "firewalld-public").is_none());
        assert!(items.iter().all(|item| item.step.program == "sudo"));
    }

    #[test]
    fn advisories_match_the_distribution() {
        for (manager, distro, line) in [
            (Manager::Pacman, "Arch Linux", "arch-audit"),
            (
                Manager::Apt,
                "Debian GNU/Linux 13 (trixie)",
                "debsecan --suite trixie --only-fixed",
            ),
            (Manager::Apt, "Debian GNU/Linux forky/sid", "debsecan"),
            (Manager::Apt, "Debian GNU/Linux", "debsecan"),
            (Manager::Apt, "Ubuntu 26.04 LTS", "pro security-status"),
            (
                Manager::Dnf,
                "Fedora Linux 43",
                "dnf --cacheonly updateinfo list --security",
            ),
        ] {
            let items = build(&system(Some(manager), distro), false, &[]);
            assert_eq!(find(&items, "advisories").unwrap().step.line(), line);
        }
    }
}
