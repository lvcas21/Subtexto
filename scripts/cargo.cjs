'use strict';

const { spawn } = require('node:child_process');
const { root, cargo, env } = require('./toolchain.cjs');
const child = spawn(cargo, process.argv.slice(2), { cwd: root, env, stdio: 'inherit', windowsHide: true });
child.on('error', error => { console.error(error.code === 'ENOENT' ? 'Instala Rust/Cargo para ejecutar este comando.' : error.message); process.exitCode = 1; });
child.on('exit', code => { process.exitCode = code ?? 1; });
