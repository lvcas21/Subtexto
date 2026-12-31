'use strict';

const fs = require('node:fs');
const path = require('node:path');
const root = path.resolve(__dirname, '..');
// En un worktree, .git es un archivo que apunta a la copia principal.
function findMainRoot() {
  const marker = path.join(root, '.git');
  if (!fs.existsSync(marker) || !fs.statSync(marker).isFile()) return root;
  const gitdir = fs.readFileSync(marker, 'utf8').match(/^gitdir:\s*(.+?)\s*$/m)?.[1];
  const worktrees = gitdir && path.dirname(path.resolve(root, gitdir));
  return worktrees && path.basename(worktrees) === 'worktrees' ? path.resolve(worktrees, '../..') : root;
}
const mainRoot = findMainRoot();
const localTools = path.join(root, '.tools');
const tools = fs.existsSync(path.join(localTools, 'cargo')) ? localTools : path.join(mainRoot, '.tools');
const windows = process.platform === 'win32';
const localCargo = path.join(tools, 'cargo', 'bin', windows ? 'cargo.exe' : 'cargo');
const env = { ...process.env };
let cargo = 'cargo';
if (fs.existsSync(localCargo)) {
  cargo = localCargo;
  env.CARGO_HOME = path.join(tools, 'cargo');
  env.RUSTUP_HOME = path.join(tools, 'rustup');
  const entries = [path.dirname(cargo)];
  const llvmRoot = path.join(tools, 'llvm-mingw');
  if (windows && fs.existsSync(llvmRoot)) {
    const distribution = fs.readdirSync(llvmRoot, { withFileTypes: true }).find(entry => entry.isDirectory() && entry.name.startsWith('llvm-mingw'));
    if (distribution) {
      const bin = path.join(llvmRoot, distribution.name, 'bin');
      entries.push(bin);
      env.CC_x86_64_pc_windows_gnu = path.join(bin, 'x86_64-w64-mingw32-gcc.exe');
      env.CXX_x86_64_pc_windows_gnu = path.join(bin, 'x86_64-w64-mingw32-g++.exe');
      const rustTarget = path.join(tools, 'rustup', 'toolchains', 'stable-x86_64-pc-windows-gnu', 'lib', 'rustlib', 'x86_64-pc-windows-gnu');
      env.CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = path.join(rustTarget, 'bin', 'self-contained', 'x86_64-w64-mingw32-gcc.exe');
      // LLVM-MinGW usa compiler-rt; Rust GNU incluye sus propias bibliotecas GCC.
      const flags = env.CARGO_ENCODED_RUSTFLAGS ? env.CARGO_ENCODED_RUSTFLAGS.split('\x1f') : (env.RUSTFLAGS || '').split(/\s+/).filter(Boolean);
      env.CARGO_ENCODED_RUSTFLAGS = [...flags, '-C', 'link-self-contained=yes', '-L', 'native=' + path.join(rustTarget, 'lib', 'self-contained')].join('\x1f');
    }
  }
  const binutils = path.join(tools, 'binutils', 'mingw64', 'bin');
  if (windows && fs.existsSync(path.join(binutils, 'dlltool.exe'))) entries.unshift(binutils);
  env.PATH = entries.join(path.delimiter) + path.delimiter + (env.PATH || env.Path || '');
}
module.exports = { root, mainRoot, cargo, env };
