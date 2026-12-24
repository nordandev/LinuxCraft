// Made by Nordan
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const version = readFileSync("Cargo.toml", "utf8").match(/^version = "([0-9]+\.[0-9]+\.[0-9]+)"$/m)?.[1];
if (!version || process.argv.length !== 4) throw new Error("Run node packaging/package.mjs <executable> <AppImage>.");
const binary = readFileSync(process.argv[2]);
const image = readFileSync(process.argv[3]);
for (const bytes of [binary, image]) {
  if (bytes.subarray(0, 6).toString("hex") !== "7f454c460201" || bytes.readUInt16LE(18) !== 62) {
    throw new Error("Expected an x86_64 Linux executable.");
  }
}
if (image.subarray(8, 11).toString("hex") !== "414902") throw new Error("Expected a type 2 AppImage.");
const dist = join("dist", version);
const app = "LinuxCraft-" + version + "-linux-x86_64.AppImage";
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const write = (name, data) => writeFileSync(join(dist, name), data, { flag: "wx" });
mkdirSync(dist, { recursive: true });
if (readdirSync(dist).length) throw new Error("The release folder must be empty.");
const input = process.env.LINUXCRAFT_SIGN_STDIN === "1" ? readFileSync(0) : undefined;
function sign(name) {
  execFileSync(process.execPath, ["packaging/sign.mjs", join(dist, name)], {
    stdio: input ? ["pipe", "inherit", "inherit"] : "inherit", input,
  });
}
try {
  write("linuxcraft", binary);
  write(app, image);
  write("linuxcraft-release-key.asc", readFileSync("packaging/linuxcraft-release-key.asc"));
  write("manifest.json", JSON.stringify({
    version, arch: "x86_64", sha256: sha(binary), appimage_sha256: sha(image),
  }, null, 2) + "\n");
  for (const name of ["linuxcraft", app, "manifest.json"]) sign(name);
  const sums = readdirSync(dist).sort().map(name => sha(readFileSync(join(dist, name))) + "  " + name);
  write("SHA256SUMS.txt", sums.join("\n") + "\n");
  sign("SHA256SUMS.txt");
  console.log("Signed release files in " + dist);
} finally {
  input?.fill(0);
}
