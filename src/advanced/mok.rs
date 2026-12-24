// Made by Nordan
//! Requests enrollment of a public Machine Owner Key certificate. Firmware confirmation stays manual.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    path::Path,
    process::Command,
    sync::Mutex,
};

const MAX: u64 = 64 * 1024 - 1;
const NEW: &str = "this certificate is not enrolled";
const PENDING: &str = "this certificate is already in the enrollment request";
const SEQUENCE: u8 = 0x30;
const BITS: u8 = 0x03;

// Binds apply to the certificate shown by the last preview in this process.
static REVIEWED: Mutex<Option<(String, Vec<u8>)>> = Mutex::new(None);

struct Certificate {
    subject: String,
    issuer: String,
    serial: String,
    from: String,
    until: String,
}

/// Reads one DER value with the expected tag. Rejects lengths that are not in the shortest form.
fn next<'a>(der: &mut &'a [u8], tag: u8) -> Option<&'a [u8]> {
    let (start, size) = match **der {
        [t, n @ ..=0x7f, ..] if t == tag => (2, n.into()),
        [t, 0x81, n @ 0x80..=0xff, ..] if t == tag => (3, n.into()),
        [t, 0x82, a @ 1..=0xff, b, ..] if t == tag => (4, u16::from_be_bytes([a, b]).into()),
        _ => return None,
    };
    let (value, rest) = der[start..].split_at_checked(size)?;
    *der = rest;
    Some(value)
}

fn hex(bytes: &[u8]) -> String {
    let pairs: Vec<_> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    pairs.join(":")
}

// Debug formatting escapes control characters in certificate names.
fn common_name(mut names: &[u8]) -> Option<String> {
    let mut found = Vec::new();
    while !names.is_empty() {
        let mut set = next(&mut names, 0x31)?;
        while !set.is_empty() {
            let mut pair = next(&mut set, SEQUENCE)?;
            let id = next(&mut pair, 0x06)?;
            let tag = *pair.first()?;
            let value = next(&mut pair, tag)?;
            if !pair.is_empty() {
                return None;
            }
            if id == [0x55, 4, 3] {
                found.push(format!("{:?}", String::from_utf8_lossy(value)));
            }
        }
    }
    Some(if found.is_empty() {
        "No common name".into()
    } else {
        found.join(", ")
    })
}

fn date(der: &mut &[u8]) -> Option<String> {
    let (century, time) = match next(der, 0x17) {
        Some(t) if t.len() == 13 => (if t[0] >= b'5' { "19" } else { "20" }, t),
        Some(_) => return None,
        None => ("", next(der, 0x18).filter(|t| t.len() == 15)?),
    };
    let digits = time.strip_suffix(b"Z")?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let text = format!("{century}{}", str::from_utf8(digits).ok()?);
    Some(format!("{}-{}-{}", &text[..4], &text[4..6], &text[6..8]))
}

/// Accepts exactly one X.509 certificate. Private keys and key bundles have a different structure.
fn parse(mut der: &[u8]) -> Option<Certificate> {
    let mut cert = next(&mut der, SEQUENCE)?;
    let mut body = next(&mut cert, SEQUENCE)?;
    let algorithm = next(&mut cert, SEQUENCE)?;
    let signature = next(&mut cert, BITS)?;
    if !der.is_empty() || !cert.is_empty() || !matches!(signature, [0, _, ..]) {
        return None;
    }
    if next(&mut body, 0xa0).is_some_and(|v| !matches!(v, [2, 1, 0..=2])) {
        return None;
    }
    let serial = next(&mut body, 0x02).filter(|s| !s.is_empty())?;
    if next(&mut body, SEQUENCE)? != algorithm {
        return None;
    }
    let issuer = common_name(next(&mut body, SEQUENCE)?)?;
    let mut validity = next(&mut body, SEQUENCE)?;
    let (from, until) = (date(&mut validity)?, date(&mut validity)?);
    let subject = common_name(next(&mut body, SEQUENCE)?)?;
    let mut key = next(&mut body, SEQUENCE)?;
    next(&mut key, SEQUENCE)?;
    let bits = next(&mut key, BITS)?;
    for tag in [0x81, 0x82, 0xa3] {
        next(&mut body, tag);
    }
    if !validity.is_empty() || !key.is_empty() || bits.len() < 2 || !body.is_empty() {
        return None;
    }
    Some(Certificate {
        subject,
        issuer,
        serial: hex(match serial {
            [0, rest @ ..] if !rest.is_empty() => rest,
            all => all,
        }),
        from,
        until,
    })
}

fn load(input: &str) -> Result<(Vec<u8>, Certificate), String> {
    if input.chars().any(char::is_control) || !Path::new(input).is_absolute() {
        return Err("Enter the absolute path of one DER certificate on a single line.".into());
    }
    let failed = |e: io::Error| format!("Could not read the certificate. {e}");
    // Check before opening. Opening a pipe would wait for a writer.
    if !fs::metadata(input).map_err(failed)?.is_file() {
        return Err("The certificate must be a regular file.".into());
    }
    let mut bytes = Vec::new();
    File::open(input)
        .and_then(|file| file.take(MAX + 1).read_to_end(&mut bytes))
        .map_err(failed)?;
    if bytes.len() as u64 > MAX {
        return Err("The certificate must be smaller than 64 KiB.".into());
    }
    if bytes.trim_ascii_start().starts_with(b"-----BEGIN") {
        return Err("This is a PEM file. Choose a public certificate in DER format.".into());
    }
    let certificate = parse(&bytes).ok_or(
        "This is not a single X.509 certificate in DER format. Never select a private key.",
    )?;
    Ok((bytes, certificate))
}

fn describe(input: &str, bytes: &[u8], cert: &Certificate) -> String {
    format!(
        "High risk. After you confirm this key at startup, shim trusts boot files signed with it, and your distribution may trust kernel modules too. Import only a certificate you created or verified with its owner.\n\nFile         {input:?}\nSubject      {}\nIssuer       {}\nSerial       {}\nValid        {} to {}\nSHA-256      {}\n\nCompare the full SHA-256 fingerprint with a trusted source. LinuxCraft checks the file structure, not who issued it.\n\nsudo mokutil --import <verified private copy>\n\nmokutil asks for a one-time password. The key stays untrusted until you restart and approve it in MOK Manager with that password. LinuxCraft does not restart the computer. If other keys are already waiting, the new password applies to them too.\n\nTo cancel all pending imports, run sudo mokutil --revoke-import before restarting.",
        cert.subject,
        cert.issuer,
        cert.serial,
        cert.from,
        cert.until,
        hex(&Sha256::digest(bytes)),
    )
}

/// The exit status of --test-key differs from other commands, so callers compare the message.
fn test_key(mut command: Command, path: &Path) -> Result<String, String> {
    let output = command
        .arg("--test-key")
        .arg(path)
        .output()
        .map_err(|e| format!("Could not run mokutil. {e}"))?;
    let text = [output.stdout, output.stderr].concat();
    Ok(String::from_utf8_lossy(&text)
        .replace(&*path.to_string_lossy(), "this certificate")
        .trim()
        .to_owned())
}

fn expect(text: &str, state: &str) -> Result<(), String> {
    if text.lines().any(|line| line.trim() == state) {
        Ok(())
    } else {
        Err(format!("mokutil reported: {text:?}."))
    }
}

/// Checks the file and its enrollment state without changing the system.
pub fn preview(input: &str) -> Result<String, String> {
    let mut reviewed = REVIEWED.lock().map_err(|e| e.to_string())?;
    *reviewed = None;
    let (bytes, certificate) = load(input)?;
    expect(&test_key(Command::new("mokutil"), Path::new(input))?, NEW)?;
    let text = describe(input, &bytes, &certificate);
    *reviewed = Some((input.to_owned(), bytes));
    Ok(text)
}

fn sudo_mokutil(import: bool, path: &Path) -> Result<String, String> {
    let mut command = Command::new("sudo");
    command.arg("mokutil");
    if !import {
        return test_key(command, path);
    }
    let status = command
        .arg("--import")
        .arg(path)
        .status()
        .map_err(|e| format!("Could not run sudo. {e}"))?;
    if status.success() {
        Ok(String::new())
    } else {
        Err(format!("mokutil could not request the import ({status})."))
    }
}

// The file is private to this account and removed on drop.
fn stage(bytes: &[u8]) -> Result<tempfile::NamedTempFile, String> {
    tempfile::NamedTempFile::new()
        .and_then(|mut file| file.write_all(bytes).map(|()| file))
        .map_err(|e| format!("Could not prepare the certificate. {e}"))
}

fn import(
    bytes: &[u8],
    mut mokutil: impl FnMut(bool, &Path) -> Result<String, String>,
) -> Result<(), String> {
    let copy = stage(bytes)?;
    // Only root can read pending requests. Importing a known key could also cancel its removal.
    expect(&mokutil(false, copy.path())?, NEW)?;
    mokutil(true, copy.path())?;
    // A fresh copy detects changes to the first one during the password prompts.
    let copy = stage(bytes)?;
    mokutil(false, copy.path())
        .and_then(|text| expect(&text, PENDING))
        .map_err(|e| {
            format!("Could not verify the import request. {e} Before restarting, check sudo mokutil --list-new. Use sudo mokutil --revoke-import to cancel all pending imports.")
        })
}

fn take_reviewed(input: &str) -> Result<Vec<u8>, String> {
    let reviewed = REVIEWED.lock().map_err(|e| e.to_string())?.take();
    let (bytes, _) = load(input)?;
    if reviewed.is_some_and(|(path, seen)| path == input && seen == bytes) {
        Ok(bytes)
    } else {
        Err("The certificate changed or was not reviewed. Review it again.".into())
    }
}

/// Call after `preview` and a typed confirmation in the same process. Each preview allows one import.
pub fn apply(input: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    import(&take_reviewed(input)?, sudo_mokutil)?;
    println!(
        "Import requested. Restart when ready, then compare the certificate in MOK Manager before approving it."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A public test certificate. Its private key was deleted.
    const CERT: &str = "308201483081fba0030201020214099240067db6103444dede912fa88c3ddf988cd2300506032b6570301a311830160603550403\
0c0f4c696e757843726166742074657374301e170d3236313232343230343535385a170d3336313232313230343535385a301a31\
18301606035504030c0f4c696e757843726166742074657374302a300506032b6570032100bdd3eb585eaf482b0d219f08620d0c\
49bc9c9d2a2c6658b0e52918daf10d1fdfa3533051301d0603551d0e0416041411f39441e8008ca5ae8253b637a14d9e86035116\
301f0603551d2304183016801411f39441e8008ca5ae8253b637a14d9e86035116300f0603551d130101ff040530030101ff3005\
06032b657003410017242ce364da8340962d162dd49f62a9d0ab67750d62e75d2f3920d04016e9a1b9453f53f895974b2dc62dca\
36e1e1d0fc685c71172539ab753469b43c63a500";

    fn cert() -> Vec<u8> {
        (0..CERT.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&CERT[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn review_matches_openssl() {
        let bytes = cert();
        let text = describe("/tmp/a\u{202e}.der", &bytes, &parse(&bytes).unwrap());
        for part in [
            "\"LinuxCraft test\"",
            "09:92:40:06:7D:B6:10:34:44:DE:DE:91:2F:A8:8C:3D:DF:98:8C:D2",
            "2026-12-24 to 2036-12-21",
            "E5:DE:47:A8:BA:B4:B9:59:9F:FF:1A:73:1E:29:3B:95:8B:AC:15:A3:F2:F1:11:A1:60:5E:06:BF:A9:8F:0F:84",
            "\\u{202e}",
        ] {
            assert!(text.contains(part), "{part}");
        }
    }

    #[test]
    fn malformed_certificates_are_rejected() {
        let good = cert();
        for size in 0..good.len() {
            assert!(parse(&good[..size]).is_none());
        }
        assert!(parse(&[&good[..], &[0]].concat()).is_none());
        // The inner and outer signature algorithms must match.
        let mut bad = good.clone();
        let algorithm = good.len() - 68;
        bad[algorithm] ^= 1;
        assert!(parse(&bad).is_none());
        // Arbitrary corruption must not panic.
        for i in 0..good.len() {
            for value in [0, 0x7f, 0x82, 0xff] {
                let mut bad = good.clone();
                bad[i] = value;
                let _ = parse(&bad);
            }
        }
        // An Ed25519 PKCS#8 private key made of zeros.
        let mut key = b"\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20".to_vec();
        key.extend([0; 32]);
        assert!(parse(&key).is_none());
    }

    #[test]
    fn unsuitable_files_are_rejected() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("key.der");
        let input = path.to_str().unwrap();
        for bad in [
            "",
            "key.der",
            &format!("{input}\n"),
            root.path().to_str().unwrap(),
        ] {
            assert!(load(bad).is_err());
        }
        fs::write(&path, "-----BEGIN PRIVATE KEY-----").unwrap();
        assert!(load(input).err().unwrap().contains("PEM"));
        fs::write(&path, vec![0; MAX as usize + 1]).unwrap();
        assert!(load(input).err().unwrap().contains("64 KiB"));
        fs::write(&path, cert()).unwrap();
        assert_eq!(load(input).unwrap().0, cert());
    }

    #[test]
    fn a_review_covers_one_unchanged_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("key.der");
        let input = path.to_str().unwrap();
        fs::write(&path, cert()).unwrap();
        let review = |path: &str, bytes| {
            *REVIEWED.lock().unwrap() = Some((path.to_owned(), bytes));
        };
        assert!(take_reviewed(input).is_err());
        review(input, cert());
        assert_eq!(take_reviewed(input).unwrap(), cert());
        assert!(take_reviewed(input).is_err());
        review("/other.der", cert());
        assert!(take_reviewed(input).is_err());
        review(input, vec![0]);
        assert!(take_reviewed(input).is_err());
    }

    #[test]
    fn import_checks_the_state_before_and_after() {
        let run = |replies: [&str; 2]| {
            let (mut replies, mut calls) = (replies.into_iter(), Vec::new());
            let result = import(&cert(), |import, path| {
                assert_eq!(fs::read(path).unwrap(), cert());
                calls.push(import);
                Ok(if import { "" } else { replies.next().unwrap() }.into())
            });
            (result, calls)
        };
        let (result, calls) = run([NEW, PENDING]);
        assert!(result.is_ok());
        assert_eq!(calls, [false, true, false]);
        for state in [PENDING, "this certificate is blocked in dbx", ""] {
            let (result, calls) = run([state, ""]);
            assert!(result.is_err());
            assert_eq!(calls, [false]);
        }
        assert!(run([NEW, NEW]).0.unwrap_err().contains("--revoke-import"));
        let mut calls = 0;
        let failed = import(&cert(), |import, _| {
            calls += 1;
            if import {
                Err("Cancelled".into())
            } else {
                Ok(NEW.into())
            }
        });
        assert_eq!((failed, calls), (Err("Cancelled".into()), 2));
    }
}
