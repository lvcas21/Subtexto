'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const tools = path.join(root, '.tools');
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
      env.CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = path.join(bin, 'x86_64-w64-mingw32-gcc.exe');
      env.CC_x86_64_pc_windows_gnu = env.CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER;
      env.CXX_x86_64_pc_windows_gnu = path.join(bin, 'x86_64-w64-mingw32-g++.exe');
      const rustLibraries = path.join(tools, 'rustup', 'toolchains', 'stable-x86_64-pc-windows-gnu', 'lib', 'rustlib', 'x86_64-pc-windows-gnu', 'lib', 'self-contained');
      env.CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = path.join(tools, 'rustup', 'toolchains', 'stable-x86_64-pc-windows-gnu', 'lib', 'rustlib', 'x86_64-pc-windows-gnu', 'bin', 'self-contained', 'x86_64-w64-mingw32-gcc.exe');
      // LLVM-MinGW usa compiler-rt; Rust GNU incluye sus propias bibliotecas GCC.
      const flags = env.CARGO_ENCODED_RUSTFLAGS ? env.CARGO_ENCODED_RUSTFLAGS.split('\x1f') : (env.RUSTFLAGS || '').split(/\s+/).filter(Boolean);
      env.CARGO_ENCODED_RUSTFLAGS = [...flags, '-C', 'link-self-contained=yes', '-L', 'native=' + rustLibraries].join('\x1f');
    }
  }
  const binutils = path.join(tools, 'binutils', 'mingw64', 'bin');
  if (windows && fs.existsSync(path.join(binutils, 'dlltool.exe'))) entries.unshift(binutils);
  env.PATH = entries.join(path.delimiter) + path.delimiter + (env.PATH || env.Path || '');
}
const child = spawn(cargo, process.argv.slice(2), { cwd: root, env, stdio: 'inherit', windowsHide: true });
child.on('error', error => { console.error(error.code === 'ENOENT' ? 'Instala Rust/Cargo para ejecutar este comando.' : error.message); process.exitCode = 1; });
child.on('exit', code => { process.exitCode = code ?? 1; });
