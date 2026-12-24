// Made by Nordan
use backhand::{FilesystemCompressor, FilesystemWriter, NodeHeader, compression::Compressor};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::PathBuf};

const RUNTIME_SHA256: &str = "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [binary, runtime, output] = args.as_slice() else {
        return Err("Pass the Linux executable, x86_64 runtime and destination AppImage.".into());
    };
    let bytes = fs::read(runtime)?;
    if format!("{:x}", Sha256::digest(&bytes)) != RUNTIME_SHA256 {
        return Err("Unexpected AppImage runtime digest.".into());
    }
    let mut image = FilesystemWriter::default();
    image.set_root_mode(0o755);
    image.set_compressor(FilesystemCompressor::new(Compressor::Gzip, None)?);
    for (path, name) in [
        (binary.as_path(), "AppRun"),
        ("LICENSE".as_ref(), "LICENSE"),
        (
            "assets/linuxcraft.png".as_ref(),
            "dev.nordan.LinuxCraft.png",
        ),
        ("assets/LUCIDE-LICENSE.txt".as_ref(), "LUCIDE-LICENSE.txt"),
        (
            "assets/fonts/JetBrainsMono-OFL.txt".as_ref(),
            "JetBrainsMono-OFL.txt",
        ),
        (
            "assets/fonts/NerdFonts-LICENSE.txt".as_ref(),
            "NerdFonts-LICENSE.txt",
        ),
        (
            "packaging/AppImage-LICENSE.txt".as_ref(),
            "AppImage-LICENSE.txt",
        ),
        (
            "packaging/dev.nordan.LinuxCraft.desktop".as_ref(),
            "dev.nordan.LinuxCraft.desktop",
        ),
        (
            "packaging/linuxcraft-release-key.asc".as_ref(),
            "linuxcraft-release-key.asc",
        ),
        ("docs/install.md".as_ref(), "install.md"),
    ] {
        image.push_file_from_path(
            path,
            name,
            NodeHeader {
                permissions: if name == "AppRun" { 0o755 } else { 0o644 },
                ..Default::default()
            },
        )?;
    }
    image.push_symlink(
        "dev.nordan.LinuxCraft.png",
        ".DirIcon",
        NodeHeader {
            permissions: 0o777,
            ..Default::default()
        },
    )?;
    let mut file = fs::File::create_new(output)?;
    file.write_all(&bytes)?;
    image.write_with_offset(file, bytes.len() as u64)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(output, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}
