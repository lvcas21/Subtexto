'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { root, cargo, env } = require('./toolchain.cjs');
const targetTriple = process.env.SUBTEXTO_RUST_TARGET || 'x86_64-pc-windows-gnu';
const metadata = JSON.parse(execFileSync(cargo, ['metadata','--locked','--format-version','1','--filter-platform',targetTriple], { cwd:root, env, encoding:'utf8', maxBuffer:32*1024*1024, windowsHide:true }));
const resolved = new Set(metadata.resolve.nodes.map(node=>node.id));
const packages = metadata.packages.filter(item=>item.source && resolved.has(item.id)).sort((a,b)=>a.name.localeCompare(b.name)||a.version.localeCompare(b.version));
const sections = ['SUBTEXTO — Licencias de dependencias Rust para Windows x64\n\nGenerado a partir de Cargo.lock. Incluye dependencias de compilación y pruebas como referencia. Los componentes de audio, video, modelos y tipografías se detallan en TERCEROS.txt.\n'];
for (const item of packages) {
  const directory = path.dirname(item.manifest_path);
  const files = fs.readdirSync(directory).filter(name=>/^(LICENSE|LICENCE|COPYING|NOTICE|AUTHORS)([._-]|$)/i.test(name) && fs.statSync(path.join(directory,name)).isFile());
  if (item.license_file && !files.includes(item.license_file)) files.push(item.license_file);
  sections.push(`\n${'='.repeat(72)}\n${item.name} ${item.version}\nLicencia: ${item.license || 'Ver texto adjunto'}\nRepositorio: ${item.repository || 'https://crates.io/crates/'+item.name}\nAutores: ${(item.authors || []).join(', ')}\n`);
  for (const name of files.sort()) sections.push(`\n--- ${path.basename(name)} ---\n${fs.readFileSync(path.resolve(directory,name),'utf8').trim()}\n`);
}
const target = path.join(root,'THIRD_PARTY_LICENSES.txt');
fs.writeFileSync(target,sections.join('').replace(/[ \t]+$/gm,''),'utf8');
console.log(`Licencias de ${packages.length} paquetes: ${path.basename(target)}`);
