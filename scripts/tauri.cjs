'use strict';

const path = require('node:path');
const { root, env } = require('./toolchain.cjs');
Object.assign(process.env, env);
process.chdir(root);
let cli;
try { cli = require.resolve('@tauri-apps/cli/tauri.js', { paths: [path.join(root, '.tools/tauri-cli'), root] }); }
catch {
  console.error('Instala la CLI de Tauri: npm install --prefix .tools/tauri-cli --no-save --package-lock=false @tauri-apps/cli@2');
  process.exit(1);
}
require(cli);
