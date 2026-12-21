// Builds the engine (piko-daemon) and the CLI (piko) from the workspace and copies them to
// src-tauri/binaries/, named with the target triple the way Tauri expects sidecars. The
// installer then ships them next to the app, which is where the app looks for the engine.
//
// usage: node scripts/prepare-sidecars.mjs [--debug]

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const debug = process.argv.includes('--debug');
const appDir = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = resolve(appDir, '..', '..');
const profile = debug ? 'debug' : 'release';

const triple = /^host:\s*(\S+)/m.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))?.[1];
if (!triple) throw new Error('cannot determine the Rust host triple from `rustc -vV`');
const exe = triple.includes('windows') ? '.exe' : '';

const cargoArgs = ['build', '-p', 'piko-daemon', '-p', 'piko-cli'];
if (!debug) cargoArgs.push('--release');
execFileSync('cargo', cargoArgs, { cwd: repoRoot, stdio: 'inherit' });

// Cargo builds into this directory when it is set. Copying from the usual one instead would
// ship whatever was built there last.
const target = process.env.CARGO_TARGET_DIR ?? 'target';
const outDir = join(appDir, 'src-tauri', 'binaries');
mkdirSync(outDir, { recursive: true });
for (const name of ['piko-daemon', 'piko']) {
  const from = resolve(repoRoot, target, profile, name + exe);
  const to = join(outDir, `${name}-${triple}${exe}`);
  copyFileSync(from, to);
  console.log(`sidecar: ${to}`);
}
