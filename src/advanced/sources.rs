// Made by Nordan
//! Third-party package sources with explicit trust decisions.
//! Input: chaotic-aur | cachyos | terra-add | terra | ppa:owner/name
use crate::system::available;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::Path,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "Enter chaotic-aur, cachyos, terra-add, terra or ppa:owner/name.";
const CONF: &str = "/etc/pacman.conf";
const STAGED: &str = "/etc/pacman.conf.linuxcraft-new";
const TERRA_KEYS: &str = "terra-gpg-keys";
const TERRA_ON: &[&str] = &["dnf5", "config-manager", "setopt", "terra.enabled=1"];
const TERRA_ADD: &[&str] = &[
    "dnf5",
    "config-manager",
    "addrepo",
    "--id=terra",
    "--save-filename=linuxcraft-terra.repo",
    "--set=baseurl=https://repos.fyralabs.com/terra$releasever",
    "--set=gpgkey=https://repos.fyralabs.com/terra$releasever/key.asc",
    "--set=gpgcheck=1",
    "--set=repo_gpgcheck=1",
    "--set=sslverify=1",
    "--set=enabled=0",
];

#[derive(Debug, PartialEq)]
struct Repo {
    id: &'static str,
    // Full fingerprint published by the project.
    key: &'static str,
    keyring: &'static str,
    mirrors: &'static str,
    first: bool,
    note: &'static str,
    docs: &'static str,
}

const CHAOTIC: Repo = Repo {
    id: "chaotic-aur",
    key: "EF925EA60F33D0CB85C44AD13056513887B78AEB",
    keyring: "chaotic-keyring",
    mirrors: "chaotic-mirrorlist",
    first: false,
    note: "Chaotic-AUR ships prebuilt AUR packages. Arch Linux does not review them.",
    docs: "https://aur.chaotic.cx/docs",
};

const CACHYOS: Repo = Repo {
    id: "cachyos",
    key: "882DCFE48E2051D48E2562ABF3B607488DB35A47",
    keyring: "cachyos-keyring",
    mirrors: "cachyos-mirrorlist",
    first: true,
    note: "This repository takes priority over Arch Linux. The next upgrade can replace Arch packages, including pacman itself, with CachyOS builds.",
    docs: "https://wiki.cachyos.org/features/optimized_repos/",
};

#[derive(Debug, PartialEq)]
enum Source<'a> {
    Pacman(&'static Repo),
    TerraAdd,
    Terra,
    Ppa(&'a str, &'a str),
}

/// Describes the change after checking tools, keys and configuration. Changes nothing.
pub fn preview(input: &str) -> Result<String, String> {
    match parse(input)? {
        Source::Pacman(repo) => plan(repo).map(|plan| plan.describe(repo)),
        Source::TerraAdd => {
            let release = new_terra()?;
            let args = TERRA_ADD
                .iter()
                .map(|arg| {
                    if arg.contains('$') {
                        format!("'{arg}'")
                    } else {
                        arg.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            Ok(format!(
                "Add a disabled Terra source for Fedora {release}. DNF checks for duplicate IDs and keeps existing files. No key is imported. Check linuxcraft-terra.repo in your DNF repository directory before enabling it with terra.\n\nsudo {args}"
            ))
        }
        Source::Terra => {
            let key = terra("0")?;
            Ok(format!(
                "Enable the configured Terra repository for all users. Its packages can replace Fedora packages. Package signature checks are on. DNF may ask to import the key on first use. Compare its fingerprint with the one published by Terra before you accept.\n\nKey  {key}\n\nsudo {}\n\nTo undo this, set terra.enabled=0.",
                TERRA_ON.join(" ")
            ))
        }
        Source::Ppa(owner, name) => {
            ppa_ready(owner, name)?;
            Ok(format!(
                "Add a PPA run by a Launchpad user or team. Its packages can replace Ubuntu packages and run code as root. Check https://launchpad.net/~{owner}/+archive/ubuntu/{name} first.\n\nLinuxCraft asks Launchpad for the PPA and its key in a dry run and stops if there is no fingerprint to compare. The Ubuntu tool then checks the key again and stores it for this source only.\n\nadd-apt-repository --dry-run --no-update --ppa ppa:{owner}/{name}\nsudo add-apt-repository --no-update --ppa ppa:{owner}/{name}\nsudo apt-get update\n\nTo undo this, run sudo add-apt-repository --remove --ppa ppa:{owner}/{name}. Installed packages stay."
            ))
        }
    }
}

/// Call only in a terminal, after rechecking the preview and a typed confirmation.
pub fn apply(input: &str) -> Result<(), String> {
    let source = parse(input)?;
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    match source {
        Source::Pacman(repo) => enable_repo(repo, &plan(repo)?),
        Source::TerraAdd => {
            let release = new_terra()?;
            sudo(TERRA_ADD)?;
            let config = read("dnf5", &["--dump-repo-config=terra"])?;
            verified_remote(&config, "0", &release)
                .map(drop)
                .map_err(|e| {
                    format!("DNF added a source. Check linuxcraft-terra.repo before using it. {e}")
                })
        }
        Source::Terra => {
            terra("0")?;
            sudo(TERRA_ON)?;
            terra("1")
                .map(drop)
                .map_err(|e| format!("DNF finished, but the result needs a check. {e}"))
        }
        Source::Ppa(owner, name) => add_ppa(owner, name),
    }
}

fn parse(input: &str) -> Result<Source<'_>, String> {
    // Launchpad names use lower-case letters, digits and + . - after the first character.
    let valid = |name: &str| {
        (1..=100).contains(&name.len())
            && !name.starts_with(['+', '.', '-'])
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b))
    };
    match input {
        "chaotic-aur" => Ok(Source::Pacman(&CHAOTIC)),
        "cachyos" => Ok(Source::Pacman(&CACHYOS)),
        "terra-add" => Ok(Source::TerraAdd),
        "terra" => Ok(Source::Terra),
        _ => input
            .strip_prefix("ppa:")
            .and_then(|ppa| ppa.split_once('/'))
            .filter(|(owner, name)| valid(owner) && valid(name))
            .map(|(owner, name)| Source::Ppa(owner, name))
            .ok_or_else(|| USAGE.into()),
    }
}

fn read(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        // Python tools prefer LANGUAGE over LC_ALL.
        .env_remove("LANGUAGE")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run {program}. {e}"))?;
    if !output.status.success() {
        return Err(format!("{program} failed ({}).", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn done(status: io::Result<std::process::ExitStatus>, name: &str) -> Result<(), String> {
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} failed ({status}).")),
        Err(e) => Err(format!("Could not run {name}. {e}")),
    }
}

fn sudo(args: &[&str]) -> Result<(), String> {
    done(Command::new("sudo").args(args).status(), args[0])
}

fn require(tools: &[&str]) -> Result<(), String> {
    match tools.iter().find(|tool| !available(tool)) {
        Some(tool) => Err(format!("This source needs {tool}, which is not installed.")),
        None => Ok(()),
    }
}

fn value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(name, _)| name.trim() == key)
        .map_or("", |(_, value)| value.trim())
}

struct Plan {
    old: String,
    new: String,
    order: Vec<String>,
}

impl Repo {
    fn block(&self) -> String {
        // Database options are left out so that a stricter global setting still applies.
        format!(
            "[{}]\nSigLevel = PackageRequired PackageTrustedOnly\nInclude = /etc/pacman.d/{}\n",
            self.id, self.mirrors
        )
    }
}

impl Plan {
    fn describe(&self, repo: &Repo) -> String {
        format!(
            "Enable [{}] in {CONF}. {}\n\nThe keyring and mirror list packages are installed and pacman already trusts this key:\n{}\n\n{}\n\n{}\nLinuxCraft keeps a dated backup next to the file and downloads nothing. Afterward, run a full upgrade with sudo pacman -Syu. Never refresh the databases without upgrading.\n\nSHA-256 of the current file: {:x}",
            repo.id,
            repo.note,
            repo.key,
            if repo.first {
                "Insert above the first repository:"
            } else {
                "Append at the end:"
            },
            repo.block(),
            Sha256::digest(&self.old)
        )
    }
}

fn insert(config: &str, repo: &Repo) -> Result<String, String> {
    let block = repo.block();
    if !repo.first {
        return Ok(format!("{}\n\n{block}", config.trim_end()));
    }
    let mut offset = 0;
    for line in config.split_inclusive('\n') {
        let text = line.trim();
        if text.starts_with('[') && text.ends_with(']') && text != "[options]" {
            let (before, after) = config.split_at(offset);
            return Ok(format!("{before}{block}\n{after}"));
        }
        offset += line.len();
    }
    Err(format!("{CONF} has no repository section."))
}

// pacman accepts a signature only from a key with full or ultimate validity.
fn trusted(listing: &str, key: &str) -> bool {
    let lines: Vec<Vec<_>> = listing.lines().map(|l| l.split(':').collect()).collect();
    lines.windows(2).any(|pair| {
        let (primary, print) = (&pair[0], &pair[1]);
        primary[0] == "pub"
            && matches!(primary.get(1), Some(&("f" | "u")))
            // D marks a disabled key.
            && primary.get(11).is_some_and(|usage| !usage.contains('D'))
            && print[0] == "fpr"
            && print.get(9) == Some(&key)
    })
}

fn plan(repo: &Repo) -> Result<Plan, String> {
    if env::consts::ARCH != "x86_64" {
        return Err("This repository supports only x86_64.".into());
    }
    require(&[
        "pacman",
        "pacman-conf",
        "gpg",
        "sudo",
        "cp",
        "tee",
        "mv",
        "rm",
    ])?;
    let mut order: Vec<_> = read("pacman-conf", &["--repo-list"])?
        .lines()
        .map(str::to_owned)
        .collect();
    if order.iter().any(|name| name == repo.id) {
        return Err(format!("{} is already enabled.", repo.id));
    }
    let owned = |args: &[&str], name: &str| read("pacman", args).is_ok_and(|s| s.trim() == name);
    let keyring = read("pacman-conf", &["GPGDir"])?;
    let mut gpg = vec!["--homedir", keyring.trim(), "--no-permission-warning"];
    gpg.extend(["--no-auto-check-trustdb", "--lock-never", "--batch"]);
    gpg.extend(["--with-colons", "--list-keys", repo.key]);
    if !owned(&["-Qq", repo.keyring], repo.keyring)
        || !owned(
            &["-Qqo", &format!("/etc/pacman.d/{}", repo.mirrors)],
            repo.mirrors,
        )
        || !read("gpg", &gpg).is_ok_and(|listing| trusted(&listing, repo.key))
    {
        return Err(format!(
            "Install {} and {} first, and check that pacman trusts this key:\n{}\n\nLinuxCraft does not download or trust keys for you. Follow {} and compare the full fingerprint.",
            repo.keyring, repo.mirrors, repo.key, repo.docs
        ));
    }
    if !fs::symlink_metadata(CONF).is_ok_and(|m| m.is_file()) {
        return Err(format!("{CONF} is not a regular file."));
    }
    if fs::symlink_metadata(STAGED).is_ok() {
        return Err(format!(
            "Check and remove {STAGED} from an earlier attempt first."
        ));
    }
    let old = fs::read_to_string(CONF).map_err(|e| format!("Could not read {CONF}. {e}"))?;
    let new = insert(&old, repo)?;
    order.insert(if repo.first { 0 } else { order.len() }, repo.id.into());
    Ok(Plan { old, new, order })
}

fn enable_repo(repo: &Repo, plan: &Plan) -> Result<(), String> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let backup = format!("{CONF}.linuxcraft-{seconds}.bak");
    if Path::new(&backup).exists() {
        return Err(format!("{backup} already exists. Try again."));
    }
    sudo(&["cp", "-a", "-T", "--", CONF, &backup])?;
    // Copying first keeps the owner, mode and labels for the file that replaces the original.
    let result = sudo(&["cp", "-a", "-T", "--", CONF, STAGED])
        .and_then(|()| write_staged(&plan.new))
        .and_then(|()| check_staged(repo, plan))
        .and_then(|()| sudo(&["mv", "-f", "-T", "--", STAGED, CONF]));
    if let Err(error) = result {
        let _ = sudo(&["rm", "-f", "--", STAGED]);
        return Err(format!(
            "{error} Check {CONF} before you retry. Backup: {backup}"
        ));
    }
    println!("Enabled {}. Backup: {backup}", repo.id);
    println!("Run sudo pacman -Syu before you install anything from it.");
    Ok(())
}

fn write_staged(text: &str) -> Result<(), String> {
    let mut tee = Command::new("sudo")
        .args(["tee", "--", STAGED])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not run sudo. {e}"))?;
    let sent = tee
        .stdin
        .take()
        .map(|mut pipe| pipe.write_all(text.as_bytes()));
    done(tee.wait(), "tee")?;
    match sent {
        Some(Ok(())) => Ok(()),
        _ => Err("Could not write the new configuration.".into()),
    }
}

// pacman-conf must accept the new file before it replaces the current one.
fn check_staged(repo: &Repo, plan: &Plan) -> Result<(), String> {
    let same = |path, text: &str| fs::read_to_string(path).is_ok_and(|now| now == text);
    let list = read("pacman-conf", &["--config", STAGED, "--repo-list"])?;
    let options = read("pacman-conf", &["--config", STAGED, "--repo", repo.id])?;
    if !same(STAGED, &plan.new) || !list.lines().eq(&plan.order) || !signed(&options) {
        return Err("The new configuration did not pass its check.".into());
    }
    if !same(CONF, &plan.old) {
        return Err(format!("{CONF} changed during the update."));
    }
    Ok(())
}

fn signed(options: &str) -> bool {
    let has = |expected| options.lines().any(|line| line == expected);
    has("SigLevel = PackageRequired")
        && has("SigLevel = PackageTrustedOnly")
        && options.lines().any(|line| line.starts_with("Server = "))
}

fn fedora_release() -> Result<String, String> {
    let os = fs::read_to_string("/etc/os-release").map_err(|e| e.to_string())?;
    let release = value(&os, "VERSION_ID").trim_matches('"');
    if value(&os, "ID").trim_matches('"') != "fedora"
        || release.parse::<u16>().is_err()
        || !release.bytes().all(|b| b.is_ascii_digit())
        || Path::new("/run/ostree-booted").exists()
    {
        return Err("Adding Terra requires a numbered Fedora release with DNF 5.".into());
    }
    Ok(release.to_owned())
}

fn new_terra() -> Result<String, String> {
    require(&["dnf5", "sudo"])?;
    let release = fedora_release()?;
    read("dnf5", &["config-manager", "addrepo", "--help"])?;
    if read("dnf5", &["--dump-repo-config=terra"]).is_ok_and(|s| !value(&s, "enabled").is_empty()) {
        return Err("Terra is already configured. Check the existing source first.".into());
    }
    Ok(release)
}

fn verified_remote(config: &str, enabled: &str, release: &str) -> Result<String, String> {
    let base = format!("https://repos.fyralabs.com/terra{release}");
    let key = format!("{base}/key.asc");
    for (name, expected) in [
        ("baseurl", base.as_str()),
        ("gpgkey", key.as_str()),
        ("enabled", enabled),
        ("gpgcheck", "1"),
        ("repo_gpgcheck", "1"),
        ("sslverify", "1"),
        ("metalink", ""),
        ("mirrorlist", ""),
    ] {
        if value(config, name) != expected {
            return Err(format!(
                "Unexpected Terra setting for {name}. Check the source before enabling it."
            ));
        }
    }
    Ok(key)
}

fn terra(enabled: &str) -> Result<String, String> {
    require(&["dnf5", "rpm", "sudo"])?;
    if Path::new("/run/ostree-booted").exists() {
        return Err("Image-based systems are not supported.".into());
    }
    read("dnf5", &["config-manager", "setopt", "--help"])
        .map_err(|_| "Install the DNF 5 config-manager plugin first.".to_owned())?;
    let config = read("dnf5", &["--dump-repo-config=terra"])?;
    if value(&config, "gpgkey").starts_with("https://") {
        return verified_remote(&config, enabled, &fedora_release()?);
    }
    let key = terra_key(&config, enabled)?;
    let owner = read("rpm", &["-qf", "--qf", "%{NAME}\\n", &key]);
    if !owner.is_ok_and(|name| name.trim() == TERRA_KEYS)
        || read("rpm", &["-V", TERRA_KEYS]).is_err()
    {
        return Err(format!(
            "The Terra key is not an unmodified file from {TERRA_KEYS}."
        ));
    }
    Ok(key)
}

/// Checks the effective settings, including overrides, and returns the key file.
fn terra_key(config: &str, enabled: &str) -> Result<String, String> {
    let get = |key| value(config, key);
    // DNF prints lists with a separator. Every address must use a Terra host.
    let hosts = |key, host: &str| {
        get(key)
            .split([',', ' '])
            .filter(|url| !url.is_empty())
            .all(|url| url.starts_with(host))
    };
    if get("enabled").is_empty() {
        return Err(
            "Terra is not configured. Use terra-add to create a disabled source first.".into(),
        );
    }
    if get("enabled") != enabled {
        let state = if enabled == "0" { "already" } else { "not" };
        return Err(format!("Terra is {state} enabled."));
    }
    if get("gpgcheck") != "1" || get("sslverify") != "1" {
        return Err("Turn package signature and TLS checks back on for Terra first.".into());
    }
    if get("metalink").is_empty() && get("baseurl").is_empty()
        || !hosts("metalink", "https://tetsudou.fyralabs.com/")
        || !hosts("baseurl", "https://repos.fyralabs.com/")
        || !get("mirrorlist").is_empty()
    {
        return Err("Terra uses an unexpected address. Restore terra.repo first.".into());
    }
    get("gpgkey")
        .strip_prefix("file://")
        .filter(|path| {
            path.strip_prefix("/etc/pki/rpm-gpg/RPM-GPG-KEY-terra")
                .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_alphanumeric()))
        })
        .map(str::to_owned)
        .ok_or_else(|| "Terra does not use its packaged key file.".into())
}

// Older Ubuntu releases add PPA keys to trusted.gpg.d, where they can sign for every APT source.
fn keeps_keys_apart(release: &str) -> bool {
    let get = |key| value(release, key).trim_matches('"');
    let major = get("VERSION_ID").split('.').next().unwrap_or_default();
    get("ID") == "ubuntu" && major.parse().is_ok_and(|major: u16| major >= 24)
}

fn lists_ppa(sources: &str, owner: &str, name: &str) -> bool {
    ["ppa.launchpadcontent.net", "ppa.launchpad.net"]
        .iter()
        .any(|host| sources.contains(&format!("://{host}/{owner}/{name}/ubuntu")))
}

fn has_ppa(owner: &str, name: &str) -> Result<bool, String> {
    read("add-apt-repository", &["--list"]).map(|list| lists_ppa(&list, owner, name))
}

fn ppa_ready(owner: &str, name: &str) -> Result<(), String> {
    if !keeps_keys_apart(&fs::read_to_string("/etc/os-release").unwrap_or_default()) {
        return Err("PPAs require Ubuntu 24.04 or later. Older releases trust a PPA key for every APT source.".into());
    }
    require(&["add-apt-repository", "apt-get", "gpg", "sudo"])?;
    if has_ppa(owner, name)? {
        return Err("This PPA is already enabled.".into());
    }
    Ok(())
}

// The Ubuntu tool rejects a mismatch, but only warns when Launchpad gives no fingerprint.
fn verified(output: &str) -> bool {
    ![
        "could not get PPA signing_key_fingerprint",
        "PPA fingerprint redacted",
    ]
    .iter()
    .any(|warning| output.contains(warning))
}

fn add_ppa(owner: &str, name: &str) -> Result<(), String> {
    ppa_ready(owner, name)?;
    let ppa = format!("ppa:{owner}/{name}");
    let mut args = ["--dry-run", "--no-update", "--ppa", &ppa];
    println!("Checking {ppa} on Launchpad...");
    let output = read("add-apt-repository", &args)
        .map_err(|e| format!("{e} Check the PPA name and your connection. Nothing was added."))?;
    if !verified(&output) {
        return Err("Launchpad gave no fingerprint for this key. Nothing was added.".into());
    }
    args[0] = "add-apt-repository";
    sudo(&args)?;
    if !has_ppa(owner, name)? {
        return Err("The tool finished, but the PPA is not in the APT source list.".into());
    }
    sudo(&["apt-get", "update"]).map_err(|e| {
        format!("{e} The PPA was added, but APT could not refresh. It may not support this Ubuntu release. To remove it, run sudo add-apt-repository --remove --ppa {ppa}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCH: &str = "[options]\nColor\n#[core-testing]\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n\n[extra]\nInclude = /etc/pacman.d/mirrorlist\n";
    const TERRA: &str = "======== \"terra\" repository configuration: ========\nbaseurl = \nenabled = 0\ngpgcheck = 1\ngpgkey = file:///etc/pki/rpm-gpg/RPM-GPG-KEY-terra44\nmetalink = https://tetsudou.fyralabs.com/metalink?repo=terra44&arch=x86_64\nmirrorlist\nsslverify = 1\n";

    #[test]
    fn accepts_only_known_sources_and_plain_ppa_names() {
        assert_eq!(parse("chaotic-aur"), Ok(Source::Pacman(&CHAOTIC)));
        assert_eq!(parse("cachyos"), Ok(Source::Pacman(&CACHYOS)));
        assert_eq!(parse("terra"), Ok(Source::Terra));
        assert_eq!(
            parse("ppa:ubuntu-toolchain-r/test"),
            Ok(Source::Ppa("ubuntu-toolchain-r", "test"))
        );
        let long = format!("ppa:a/{}", "b".repeat(101));
        for input in [
            "",
            "Terra",
            " terra",
            "terra\n",
            "ppa:",
            "ppa:owner",
            "ppa:owner/",
            "ppa:/name",
            "ppa:~owner/name",
            "ppa:owner/ubuntu/name",
            "ppa:owner/..",
            "ppa:-r/name",
            "ppa:owner/--yes",
            "ppa:owner/name extra",
            "ppa:owner/$(id)",
            "ppa:Owner/name",
            "deb https://example.org stable main",
            "https://example.org/key.gpg",
            &long,
        ] {
            assert_eq!(parse(input), Err(USAGE.into()), "{input:?}");
        }
    }

    #[test]
    fn places_repositories_without_changing_other_lines() {
        let cachyos = insert(ARCH, &CACHYOS).unwrap();
        let (before, after) = ARCH.split_at(ARCH.find("[core]").unwrap());
        assert_eq!(cachyos, format!("{before}{}\n{after}", CACHYOS.block()));
        let chaotic = insert(ARCH, &CHAOTIC).unwrap();
        assert_eq!(chaotic, format!("{ARCH}\n{}", CHAOTIC.block()));
        assert_eq!(insert(ARCH.trim_end(), &CHAOTIC).unwrap(), chaotic);
        assert!(insert("[options]\n#[core]\n", &CACHYOS).is_err());
        for repo in [&CHAOTIC, &CACHYOS] {
            assert_eq!(repo.key.len(), 40);
            assert!(repo.block().contains("PackageRequired PackageTrustedOnly"));
        }
    }

    #[test]
    fn requires_the_full_fingerprint_of_a_trusted_key() {
        let listing = |validity: &str, usage: &str, key: &str| {
            format!(
                "tru::1:0:0:3:1:5\npub:{validity}:4096:1:F3B607488DB35A47:1::::::{usage}::::::23::0:\nfpr:::::::::{key}:\nuid:f::::1::HASH::CachyOS::::::::::0:\n"
            )
        };
        let key = CACHYOS.key;
        assert!(trusted(&listing("f", "scESC", key), key));
        assert!(trusted(&listing("u", "scESC", key), key));
        for validity in ["", "-", "q", "n", "m", "e", "r", "i"] {
            assert!(!trusted(&listing(validity, "scESC", key), key));
        }
        assert!(!trusted(&listing("f", "scESCD", key), key));
        let short_match = format!("{}F3B607488DB35A47", "0".repeat(24));
        assert!(!trusted(&listing("f", "scESC", &short_match), key));
        assert!(!trusted("", key));
    }

    #[test]
    fn rejects_weak_pacman_signature_levels() {
        let strict = "SigLevel = PackageRequired\nSigLevel = PackageTrustedOnly\nSigLevel = DatabaseOptional\nServer = https://example.org\n";
        assert!(signed(strict));
        for (from, to) in [
            ("PackageRequired", "PackageOptional"),
            ("PackageTrustedOnly", "PackageTrustAll"),
            ("Server", "CacheServer"),
        ] {
            assert!(!signed(&strict.replace(from, to)), "{to}");
        }
    }

    #[test]
    fn new_terra_source_is_disabled_and_pins_both_addresses() {
        assert_eq!(parse("terra-add"), Ok(Source::TerraAdd));
        assert!(
            !TERRA_ADD
                .iter()
                .any(|a| a.contains("overwrite") || a.contains("replace"))
        );
        let config = TERRA_ADD
            .iter()
            .filter_map(|s| s.strip_prefix("--set="))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("$releasever", "44");
        assert!(verified_remote(&config, "0", "44").is_ok());
        assert!(verified_remote(&config, "1", "44").is_err());
        assert!(verified_remote(&config, "0", "45").is_err());
        for field in [
            "gpgcheck=1",
            "repo_gpgcheck=1",
            "sslverify=1",
            "key.asc",
            "https://repos.fyralabs.com/",
        ] {
            assert!(verified_remote(&config.replace(field, "bad"), "0", "44").is_err());
        }
        assert!(
            verified_remote(&(config + "\nmirrorlist=https://example.com"), "0", "44").is_err()
        );
    }

    #[test]
    fn checks_effective_terra_settings() {
        assert_eq!(
            terra_key(TERRA, "0").as_deref(),
            Ok("/etc/pki/rpm-gpg/RPM-GPG-KEY-terra44")
        );
        assert!(terra_key(TERRA, "1").is_err());
        assert!(terra_key(&TERRA.replace("enabled = 0", "enabled = 1"), "1").is_ok());
        assert!(terra_key("", "0").is_err());
        for (from, to) in [
            ("gpgcheck = 1", "gpgcheck = 0"),
            ("sslverify = 1", "sslverify = 0"),
            ("https://tetsudou", "http://tetsudou"),
            ("fyralabs.com/", "fyralabs.com.example.org/"),
            ("baseurl = ", "baseurl = https://example.org/"),
            (
                "baseurl = ",
                "baseurl = https://repos.fyralabs.com/a, https://example.org/",
            ),
            ("mirrorlist", "mirrorlist = https://example.org/"),
            ("file:///etc", "https://example.org/etc"),
            ("KEY-terra44", "KEY-terra44, file:///tmp/key"),
            ("KEY-terra44", "KEY-terra/../../../tmp/key"),
        ] {
            assert!(terra_key(&TERRA.replace(from, to), "0").is_err(), "{to}");
        }
    }

    #[test]
    fn limits_ppas_to_releases_with_separate_keys() {
        assert!(keeps_keys_apart("ID=ubuntu\nVERSION_ID=\"24.04\"\n"));
        assert!(keeps_keys_apart("VERSION_ID=\"26.04\"\nID=ubuntu\n"));
        for release in [
            "",
            "ID=ubuntu\n",
            "ID=ubuntu\nVERSION_ID=\"22.04\"\n",
            "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_ID=\"24\"\n",
        ] {
            assert!(!keeps_keys_apart(release), "{release:?}");
        }
    }

    #[test]
    fn detects_ppas_and_missing_fingerprints() {
        let list = "Types: deb\nURIs: https://ppa.launchpadcontent.net/owner/name/ubuntu/\n";
        assert!(lists_ppa(list, "owner", "name"));
        assert!(!lists_ppa(list, "owner", "nam"));
        assert!(!lists_ppa(list, "wner", "name"));
        assert!(verified(
            "Adding repository.\nDRY-RUN mode: no modifications will be made\n"
        ));
        assert!(!verified(
            "Warning: could not get PPA signing_key_fingerprint from LP, using anyway"
        ));
        assert!(!verified(
            "Private PPA fingerprint redacted, using key anyway (LP: #1879781)"
        ));
    }
}
