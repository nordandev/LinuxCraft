// Made by Nordan
import { execFileSync } from "node:child_process";
import { existsSync, lstatSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";

const publicKey = new URL("linuxcraft-release-key.asc", import.meta.url);
const gitGpg = join(process.env.ProgramFiles ?? "C:/Program Files", "Git", "usr", "bin", "gpg.exe");
const gpg = process.platform === "win32" && existsSync(gitGpg) ? gitGpg : "gpg";
if (gpg === gitGpg) {
  // The keybox daemon needs Git's DLLs even when launched from PowerShell.
  process.env.PATH = dirname(gpg) + ";" + process.env.PATH;
}

function run(args, options = {}) {
  return execFileSync(gpg, ["--no-options", "--batch", ...args], {
    stdio: ["pipe", "pipe", "inherit"],
    ...options,
  });
}

function fingerprint(key) {
  const rows = run(["--with-colons", "--show-keys"], { input: key }).toString().split("\n");
  const primary = rows.filter(row => row.startsWith("pub:"));
  const id = rows.find(row => row.startsWith("fpr:"))?.split(":")[9];
  if (primary.length !== 1 || !/^[0-9A-F]{40}$/.test(id)) {
    throw new Error("Expected one OpenPGP public key with a full fingerprint.");
  }
  return id;
}

function sign(file) {
  if (!lstatSync(file).isFile()) throw new Error("Choose a regular file to sign.");
  const output = file + ".asc";
  if (existsSync(output)) throw new Error(`Signature already exists at ${output}`);

  const id = fingerprint(readFileSync(publicKey));
  // Git for Windows uses MSYS paths. Give GnuPG a relative filename on both platforms.
  const cwd = dirname(file);
  const name = "./" + basename(file);
  const input = process.env.LINUXCRAFT_SIGN_STDIN === "1" ? readFileSync(0) : undefined;
  const options = input ? ["--pinentry-mode", "loopback", "--passphrase-fd", "0"] : [];
  let signature;
  try {
    signature = run([...options, "--local-user", id, "--armor", "--output", "-", "--detach-sign", name], { cwd, input });
  } finally {
    input?.fill(0);
  }
  run(["--assert-signer", id, "--verify", "-", name], { cwd, input: signature });
  writeFileSync(output, signature, { flag: "wx" });
  console.log(`Verified and saved ${output}`);
}

try {
  if (process.argv.length !== 3 || process.argv[2].startsWith("-")) {
    throw new Error("Usage: node packaging/sign.mjs <file>");
  }
  sign(resolve(process.argv[2]));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
