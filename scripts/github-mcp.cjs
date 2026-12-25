'use strict';

const path = require('node:path');
const fs = require('node:fs');
const { spawn, spawnSync } = require('node:child_process');

const root = path.resolve(__dirname, '..');
const executable = process.env.SUBTEXTO_GITHUB_MCP || path.join(root, '.tools', 'github-mcp', 'github-mcp-server.exe');
if (!fs.existsSync(executable)) {
  console.error('Falta el servidor MCP oficial. Ejecuta scripts/setup-github-mcp.ps1.');
  process.exit(1);
}
let token = process.env.GITHUB_PAT_TOKEN || process.env.GITHUB_PERSONAL_ACCESS_TOKEN || process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
if (!token) {
  const credential = spawnSync('git', ['credential', 'fill'], {
    input: 'protocol=https\nhost=github.com\n\n', encoding: 'utf8', windowsHide: true,
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0', GCM_INTERACTIVE: 'never' },
  });
  token = credential.stdout?.split(/\r?\n/).find(line => line.startsWith('password='))?.slice(9);
}
if (!token) {
  console.error('Inicia sesión en Git Credential Manager o configura GITHUB_PAT_TOKEN en tu entorno.');
  process.exit(1);
}
const child = spawn(executable, ['stdio'], {
  stdio: 'inherit', windowsHide: true,
  env: { ...process.env, GITHUB_PERSONAL_ACCESS_TOKEN: token },
});
child.on('error', () => { console.error('No se pudo iniciar el servidor MCP de GitHub.'); process.exitCode = 1; });
child.on('exit', code => { process.exitCode = code ?? 1; });
process.on('SIGINT', () => child.kill());
process.on('SIGTERM', () => child.kill());
