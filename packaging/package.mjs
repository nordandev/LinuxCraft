// Made by Nordan
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const version = readFileSync("Cargo.toml", "utf8").match(/^version = "([0-9]+\.[0-9]+\.[0-9]+)"$/m)?.[1];
if (!version || process.argv.length !== 3) throw new Error("Run node packaging/package.mjs <signed executable>.");
const source = resolve(process.argv[2]);
const binary = readFileSync(source);
if (binary.subarray(0, 6).toString("hex") !== "7f454c460201" || binary.readUInt16LE(18) !== 62) {
  throw new Error("Expected an x86_64 Linux executable.");
}
const gpg = process.platform === "win32" ? join(process.env.ProgramFiles, "Git/usr/bin/gpg.exe") : "gpg";
const signer = "E66D66D47E57158A1ADD9420C8F2C488E71750DE";
const folder = "LinuxCraft-" + version;
const dist = join("dist", version);
const archive = folder + "-linux-x86_64.tar.gz";
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const write = (name, data) => writeFileSync(join(dist, name), data, { flag: "wx" });
const sign = name => execFileSync(process.execPath, ["packaging/sign.mjs", join(dist, name)], { stdio: "inherit" });

// Write ordinary USTAR entries with Linux file modes even when packaging on Windows.
function entry(name, data) {
  const block = Buffer.alloc(512);
  const octal = (offset, width, n) => block.write(n.toString(8).padStart(width - 1, "0"), offset, width - 1, "ascii");
  const path = folder + "/" + name;
  if (Buffer.byteLength(path) >= 100) throw new Error("Archive name too long.");
  block.write(path);
  octal(100, 8, name === "linuxcraft" ? 0o755 : 0o644);
  octal(108, 8, 0);
  octal(116, 8, 0);
  octal(124, 12, data.length);
  octal(136, 12, Math.floor(Date.now() / 1000));
  block.fill(32, 148, 156);
  block.write("0", 156);
  block.write("ustar\x0000", 257);
  octal(148, 7, block.reduce((sum, byte) => sum + byte, 0));
  block[154] = 0;
  return [block, data, Buffer.alloc((512 - (data.length % 512)) % 512)];
}

mkdirSync(dist, { recursive: true });
if (readdirSync(dist).length) throw new Error("The release folder must be empty.");
const files = {
  linuxcraft: binary,
  "linuxcraft.asc": readFileSync(source + ".asc"),
  "linuxcraft-release-key.asc": readFileSync("packaging/linuxcraft-release-key.asc"),
};
for (const [name, data] of Object.entries(files)) write(name, data);
execFileSync(gpg, ["--no-options", "--batch", "--assert-signer", signer, "--verify", "linuxcraft.asc", "linuxcraft"],
  { cwd: dist, stdio: "inherit" });
for (const path of [
  "LICENSE", "assets/linuxcraft.png", "assets/LUCIDE-LICENSE.txt",
  "assets/fonts/JetBrainsMono-OFL.txt", "assets/fonts/NerdFonts-LICENSE.txt",
  "packaging/dev.nordan.LinuxCraft.desktop", "docs/install.md",
]) files[path.split("/").pop()] = readFileSync(path);

const blocks = Object.entries(files).flatMap(([name, data]) => entry(name, data));
write(archive, gzipSync(Buffer.concat([...blocks, Buffer.alloc(1024)]), { level: 9 }));
write("manifest.json", JSON.stringify({ version, arch: "x86_64", sha256: sha(binary) }, null, 2) + "\n");
sign(archive);
sign("manifest.json");
const sums = readdirSync(dist).sort().map(name => sha(readFileSync(join(dist, name))) + "  " + name);
write("SHA256SUMS.txt", sums.join("\n") + "\n");
sign("SHA256SUMS.txt");
console.log("Signed release files in " + dist);
