'use strict';

// Crea una carpeta de trabajo independiente para una rama: npm run worktree -- <rama>
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync, execSync } = require('node:child_process');
const { mainRoot } = require('./toolchain.cjs');

const branch = process.argv[2];
if (!branch || branch.startsWith('-') || process.argv.length > 3) {
  console.error('Uso: npm run worktree -- <rama>   (ejemplo: feat/29-vista-proyectos)');
  process.exit(1);
}
const git = (...args) => execFileSync('git', args, { cwd: mainRoot, stdio: 'inherit' });
const exists = ref => {
  try { execFileSync('git', ['show-ref', '--verify', '--quiet', ref], { cwd: mainRoot }); return true; }
  catch { return false; }
};

try {
  git('check-ref-format', '--branch', branch);
  const target = path.join(path.dirname(mainRoot), `${path.basename(mainRoot)}-worktrees`, branch.replaceAll('/', '-'));
  if (fs.existsSync(target)) throw new Error(`Ya existe ${target}`);
  git('fetch', 'origin');
  if (exists(`refs/heads/${branch}`)) git('worktree', 'add', target, branch);
  else if (exists(`refs/remotes/origin/${branch}`)) git('worktree', 'add', '--track', '-b', branch, target, `origin/${branch}`);
  else git('worktree', 'add', '--no-track', '-b', branch, target, 'origin/main');

  // Se copian, no se enlazan: borrar el worktree nunca debe afectar a la copia principal.
  for (const folder of ['win32-x64', 'models']) {
    const source = path.join(mainRoot, 'resources', 'runtime', folder);
    if (fs.existsSync(source)) fs.cpSync(source, path.join(target, 'resources', 'runtime', folder), { recursive: true });
  }
  execSync('npm ci --ignore-scripts', { cwd: target, stdio: 'inherit' });
  console.log(`\nListo: ${target}\nAbrir: code "${target}"\nQuitar al terminar: git worktree remove "${target}"`);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
