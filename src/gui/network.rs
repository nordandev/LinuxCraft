// Made by Nordan
use super::Id;
use crate::system::available;
use std::io::{self, Read};
use std::net::IpAddr;
use std::process::{Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const TIME_LIMIT: Duration = Duration::from_secs(45);
const OUTPUT_LIMIT: u64 = 16 * 1024;

/// Returns the command that `run` would start. Sends nothing.
pub(super) fn preview(kind: &str, host: &str) -> Result<String, String> {
    let (program, args) = plan(kind, host, available)?;
    Ok(format!("{program} {}", args.join(" ")))
}

/// Blocks until the command ends or reaches the time limit.
pub(super) fn run(kind: &str, host: &str) -> Result<String, String> {
    let (program, args) = plan(kind, host, available)?;
    let (status, text) = execute(Command::new(program).args(&args), TIME_LIMIT)
        .map_err(|e| format!("Could not run {program}. {e}"))?;
    let note = match status {
        Some(status) if status.success() => return Ok(text),
        Some(status) if program == "getent" && status.code() == Some(2) => {
            "The system resolver found no match.".into()
        }
        Some(status) => format!("{program} did not succeed ({status})."),
        None => format!("Stopped after {} seconds.", TIME_LIMIT.as_secs()),
    };
    Err(format!("{text}\n\n{note}").trim_start().to_owned())
}

fn plan(
    kind: &str,
    host: &str,
    installed: impl Fn(&str) -> bool,
) -> Result<(Id, Vec<String>), String> {
    let host = host.trim();
    let is_ip = validate(host)?;
    let choices: &[(Id, &[Id])] = match kind {
        "ping" => &[("ping", &["-n", "-c", "4", "-W", "2", "-w", "10"])],
        "traceroute" => &[
            ("traceroute", &["-n", "-q", "1", "-w", "2", "-m", "20"]),
            ("tracepath", &["-n", "-m", "20"]),
        ],
        "lookup" if is_ip => &[("getent", &["hosts"])],
        "lookup" => &[("getent", &["ahosts"])],
        _ => return Err("Unknown network check.".into()),
    };
    let Some((program, args)) = choices.iter().find(|(program, _)| installed(program)) else {
        let names: Vec<_> = choices.iter().map(|(program, _)| *program).collect();
        return Err(format!("Could not find {} in PATH.", names.join(" or ")));
    };
    let args = args.iter().copied().chain([host]).map(str::to_owned);
    Ok((*program, args.collect()))
}

/// Accepts one host and reports whether it is an IP address.
fn validate(host: &str) -> Result<bool, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        let ip = ip.to_canonical();
        let broadcast = matches!(ip, IpAddr::V4(ip) if ip.is_broadcast());
        if broadcast || ip.is_multicast() || ip.is_unspecified() {
            return Err("Enter the address of a single host.".into());
        }
        return Ok(true);
    }
    let name = host.strip_suffix('.').unwrap_or(host);
    let labels_valid = name.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    });
    // System tools also read forms like 127.1 and 0x7f000001 as IPv4 addresses.
    let last = name.rsplit('.').next().unwrap_or_default();
    let numeric = last.bytes().all(|c| c.is_ascii_digit() || c == b'-')
        || last
            .strip_prefix("0x")
            .or_else(|| last.strip_prefix("0X"))
            .is_some_and(|hex| hex.bytes().all(|c| c.is_ascii_hexdigit()));
    if name.len() > 253 || !labels_valid || numeric {
        return Err("Enter one valid hostname or IP address.".into());
    }
    Ok(false)
}

/// The status is `None` when the time limit ended the command.
fn execute(command: &mut Command, limit: Duration) -> io::Result<(Option<ExitStatus>, String)> {
    let mut child = command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    let streams = [
        child.stdout.take().map(capture),
        child.stderr.take().map(capture),
    ];
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break Some(status);
        }
        if start.elapsed() >= limit {
            child.kill()?;
            child.wait()?;
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let mut text = String::new();
    for stream in streams.into_iter().flatten() {
        let (bytes, truncated) = stream.join().unwrap_or_default();
        text.extend(
            String::from_utf8_lossy(&bytes)
                .chars()
                .filter(|c| matches!(c, '\n' | '\t') || !c.is_control()),
        );
        if truncated {
            text.push_str("\n[Output truncated]\n");
        }
    }
    Ok((status, text.trim().to_owned()))
}

/// Keeps the start of a stream and discards the rest so the command can finish.
fn capture(mut stream: impl Read + Send + 'static) -> JoinHandle<(Vec<u8>, bool)> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let _ = stream.by_ref().take(OUTPUT_LIMIT).read_to_end(&mut kept);
        let extra = io::copy(&mut stream, &mut io::sink()).unwrap_or(0);
        (kept, extra > 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_hostname_or_address() {
        let longest_label = "a".repeat(63);
        for host in [
            "localhost",
            "example.com",
            "example.com.",
            "xn--bcher-kva.example",
            "3com.com",
            &longest_label,
        ] {
            assert_eq!(validate(host), Ok(false), "{host}");
        }
        for host in ["192.0.2.1", "127.0.0.1", "2001:db8::1", "::1"] {
            assert_eq!(validate(host), Ok(true), "{host}");
        }
    }

    #[test]
    fn rejects_options_ranges_and_shell_syntax() {
        let long_label = "a".repeat(64);
        let long_name = ["a"; 128].join(".");
        for host in [
            "",
            ".",
            "-f",
            "--help",
            "a..b",
            "example.com..",
            "bad-.example",
            "under_score.example",
            "example.com;id",
            "$(id)",
            "a b",
            "a\nb",
            "a,b",
            "https://example.com",
            "example.com:80",
            "192.0.2.0/24",
            "192.0.2.1-9",
            "1-8",
            "192.0.2.*",
            "192.0.2.256",
            "127.1",
            "2130706433",
            "0x7f000001",
            "0.0.0.0",
            "::",
            "255.255.255.255",
            "::ffff:255.255.255.255",
            "224.0.0.1",
            "ff02::1",
            "fe80::1%eth0",
            "b\u{fc}cher.example",
            &long_label,
            &long_name,
        ] {
            assert!(validate(host).is_err(), "{host:?}");
        }
    }

    #[test]
    fn plans_bounded_commands_with_installed_tools() {
        let command = |kind, host, tools: &[&str]| {
            plan(kind, host, |name| tools.contains(&name))
                .map(|(program, args)| format!("{program} {}", args.join(" ")))
        };
        let all = &["ping", "traceroute", "tracepath", "getent"];
        for (kind, host, expected) in [
            (
                "ping",
                " example.com ",
                "ping -n -c 4 -W 2 -w 10 example.com",
            ),
            ("traceroute", "::1", "traceroute -n -q 1 -w 2 -m 20 ::1"),
            ("lookup", "example.com", "getent ahosts example.com"),
            ("lookup", "192.0.2.1", "getent hosts 192.0.2.1"),
        ] {
            assert_eq!(command(kind, host, all).as_deref(), Ok(expected));
        }
        assert_eq!(
            command("traceroute", "example.com", &["tracepath"]).as_deref(),
            Ok("tracepath -n -m 20 example.com")
        );
        assert_eq!(
            command("traceroute", "example.com", &[]),
            Err("Could not find traceroute or tracepath in PATH.".into())
        );
        assert!(command("scan", "example.com", all).is_err());
        assert!(command("ping", "-f", all).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn captures_output_and_exit_status() {
        let (status, text) = execute(
            Command::new("printf").arg("one\\n\\033[31mtwo\\n"),
            Duration::from_secs(5),
        )
        .unwrap();
        assert!(status.unwrap().success());
        assert_eq!(text, "one\n[31mtwo");
    }

    #[cfg(unix)]
    #[test]
    fn stops_endless_output() {
        let start = Instant::now();
        let (status, text) = execute(&mut Command::new("yes"), Duration::from_millis(200)).unwrap();
        assert!(status.is_none());
        assert!(text.ends_with("[Output truncated]"));
        assert!(text.len() < OUTPUT_LIMIT as usize + 64);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
