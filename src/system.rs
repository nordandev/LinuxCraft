// Made by Nordan
use std::{collections::HashSet, env, fs, path::Path, process::Command};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Manager {
    Pacman,
    Apt,
    Dnf,
}

impl Manager {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pacman => "pacman",
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
        }
    }

    fn from_release(release: &str) -> Option<Self> {
        let family = format!("{} {}", field(release, "ID"), field(release, "ID_LIKE"));
        family.split_whitespace().find_map(|id| match id {
            "arch" | "manjaro" | "endeavouros" => Some(Self::Pacman),
            "debian" | "ubuntu" | "linuxmint" => Some(Self::Apt),
            "fedora" | "rhel" | "centos" => Some(Self::Dnf),
            _ => None,
        })
    }

    fn repository(self) -> Option<HashSet<String>> {
        let names = match self {
            Self::Pacman => output("pacman", &["-Slq"]),
            Self::Apt => output("apt-cache", &["pkgnames"]),
            Self::Dnf => output(
                "dnf",
                &[
                    "--cacheonly",
                    "-q",
                    "repoquery",
                    "--available",
                    "--queryformat",
                    "%{name}",
                ],
            ),
        }?;
        // A missing or unpopulated local index should not hide the entire catalog.
        let packages: HashSet<_> = names.lines().map(str::to_owned).collect();
        (!packages.is_empty()).then_some(packages)
    }

    fn installed(self) -> Option<HashSet<String>> {
        let list = match self {
            Self::Pacman => output("pacman", &["-Qq"]),
            Self::Dnf => output("rpm", &["-qa", "--qf", "%{NAME}\\n"]),
            Self::Apt => output(
                "dpkg-query",
                &["-W", "-f=${db:Status-Status} ${Package}\\n"],
            ),
        }?;
        Some(
            list.lines()
                .filter_map(|line| {
                    if self == Self::Apt {
                        line.strip_prefix("installed ")
                    } else {
                        Some(line)
                    }
                })
                .map(str::to_owned)
                .collect(),
        )
    }
}

fn field(text: &str, key: &str) -> String {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.trim_matches(['"', '\'']).to_owned())
        .unwrap_or_default()
}

pub fn available(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn file(path: &str) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn memory(input: &str) -> Option<(u64, u64)> {
    let value = |key| {
        input
            .lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let total = value("MemTotal:")?;
    Some((total.checked_sub(value("MemAvailable:")?)?, total))
}

fn disk(input: &str) -> Option<(u64, u64)> {
    let mut fields = input.lines().nth(1)?.split_whitespace();
    let size = fields.nth(1)?.parse().ok()?;
    Some((fields.next()?.parse().ok()?, size))
}

fn uptime() -> String {
    let seconds = file("/proc/uptime")
        .split('.')
        .next()
        .and_then(|s| s.parse::<u64>().ok());
    seconds
        .map(|s| format!("{} h {} min", s / 3600, s / 60 % 60))
        .unwrap_or_default()
}

pub fn usage(pair: Option<(u64, u64)>) -> String {
    match pair {
        Some((used, total)) if total > 0 => format!(
            "{:.1} / {:.1} GiB",
            used as f64 / 1048576.,
            total as f64 / 1048576.
        ),
        _ => "Unavailable".into(),
    }
}

#[derive(Default, Debug, Clone)]
pub struct System {
    pub distro: String,
    #[cfg(feature = "gui")]
    pub distro_id: String,
    #[cfg(feature = "gui")]
    pub model: String,
    #[cfg(feature = "gui")]
    pub user: String,
    #[cfg(feature = "gui")]
    pub shell: String,
    pub hostname: String,
    pub kernel: String,
    pub desktop: String,
    pub session: String,
    pub cpu: String,
    pub uptime: String,
    pub memory: Option<(u64, u64)>,
    pub disk: Option<(u64, u64)>,
    pub manager: Option<Manager>,
    pub packages: Option<HashSet<String>>,
    pub repository: Option<HashSet<String>>,
}

impl System {
    pub fn detect() -> Self {
        let release = fs::read_to_string("/etc/os-release")
            .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
            .unwrap_or_default();
        let manager = Manager::from_release(&release)
            .filter(|m| available(m.name()) && !Path::new("/run/ostree-booted").exists());
        let cpu = file("/proc/cpuinfo")
            .lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(key, _)| key.trim() == "model name")
            .map(|(_, model)| model.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_else(|| env::consts::ARCH.into());
        let distro = field(&release, "PRETTY_NAME");
        Self {
            #[cfg(feature = "gui")]
            distro_id: field(&release, "ID"),
            #[cfg(feature = "gui")]
            model: file("/sys/class/dmi/id/product_name"),
            #[cfg(feature = "gui")]
            user: env::var("USER")
                .or_else(|_| env::var("LOGNAME"))
                .unwrap_or_default(),
            #[cfg(feature = "gui")]
            shell: env::var("SHELL")
                .ok()
                .and_then(|path| Path::new(&path).file_name()?.to_str().map(str::to_owned))
                .unwrap_or_default(),
            distro: if distro.is_empty() {
                "Linux".into()
            } else {
                distro
            },
            hostname: file("/proc/sys/kernel/hostname"),
            kernel: file("/proc/sys/kernel/osrelease"),
            desktop: env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "Console".into()),
            session: env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "tty".into()),
            cpu,
            uptime: uptime(),
            memory: memory(&file("/proc/meminfo")),
            disk: output("df", &["-Pk", "/"]).and_then(|s| disk(&s)),
            manager,
            packages: manager.and_then(Manager::installed),
            repository: manager.and_then(Manager::repository),
        }
    }

    pub fn package_count(&self) -> String {
        self.packages
            .as_ref()
            .map(|p| p.len().to_string())
            .unwrap_or_else(|| "Unknown".into())
    }

    pub fn report(&self) -> String {
        self.report_with_host(&self.hostname)
    }

    #[cfg(feature = "gui")]
    pub fn report_for_sharing(&self) -> String {
        self.report_with_host("[hostname hidden]")
    }

    fn report_with_host(&self, hostname: &str) -> String {
        format!(
            "{} on {} ({})\nKernel      {}\nDesktop     {} ({})\nCPU         {}\nUptime      {}\nMemory      {}\nRoot disk   {}\nPackages    {} ({})",
            self.distro,
            hostname,
            env::consts::ARCH,
            self.kernel,
            self.desktop,
            self.session,
            self.cpu,
            self.uptime,
            usage(self.memory),
            usage(self.disk),
            self.package_count(),
            self.manager.map_or("no supported manager", Manager::name)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "gui")]
    #[test]
    fn shared_report_keeps_overview_identity_private() {
        let system = System {
            hostname: "private-host".into(),
            user: "private-user".into(),
            model: "private-model".into(),
            ..System::default()
        };
        let report = system.report_for_sharing();
        assert!(report.contains("[hostname hidden]"));
        assert!(!report.contains("private-"));
    }

    #[test]
    fn distribution_and_derivatives() {
        for (os, manager) in [
            ("ID=arch", Manager::Pacman),
            ("ID=pop\nID_LIKE=\"ubuntu debian\"", Manager::Apt),
            ("ID=fedora\nID_LIKE=debian", Manager::Dnf),
        ] {
            assert_eq!(Manager::from_release(os), Some(manager))
        }
        assert_eq!(Manager::from_release("ID=alpine"), None);
    }
    #[test]
    fn parses_resource_usage_without_guessing() {
        assert_eq!(
            memory("MemTotal: 500 kB\nMemAvailable: 100 kB"),
            Some((400, 500))
        );
        assert_eq!(memory("MemTotal: 200 kB"), None);
        assert_eq!(memory("MemTotal: 10\nMemAvailable: 11"), None);
        assert_eq!(
            disk(
                "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda3 4096 12 4084 1% /"
            ),
            Some((12, 4096))
        );
        assert_eq!(disk(""), None);
    }
}
