'use strict';

const fs = require('node:fs');
const path = require('node:path');
const root = path.resolve(__dirname, '..');
const windows = process.platform === 'win32';
const platform = process.platform === 'win32' ? 'win32' : process.platform === 'darwin' ? 'darwin' : process.platform;
const arch = process.arch === 'x64' ? 'x64' : process.arch;
const suffix = windows ? '.exe' : '';

function mediaBinary(name) {
  const override = process.env['SUBTEXTO_' + name.toUpperCase()];
  if (override) return override;
  const runtime = process.env.SUBTEXTO_RUNTIME || path.join(root, 'resources/runtime');
  const bundled = path.join(runtime, `${platform}-${arch}`, name + suffix);
  return fs.existsSync(bundled) ? bundled : name + suffix;
}

async function captureFailure(browser, output, error) {
  fs.writeFileSync(path.join(output, 'failure.txt'), String(error.stack || error));
  for (const [index, context] of (browser?.contexts() || []).entries()) {
    try { await context.pages()[0]?.screenshot({ path: path.join(output, `failure-${index}.png`), fullPage: true }); } catch {}
    try { await context.tracing.stop({ path: path.join(output, `trace-${index}.zip`) }); } catch {}
  }
}

// The application always starts in Proyectos: continue the last project, or open the example.
async function enterEditor(page) {
  await page.locator('#continue-project:visible,[data-action="Abrir ejemplo"]').first().click();
  await page.locator('#workspace').waitFor({ state: 'visible' });
}
async function enterProjects(page) {
  await page.locator('#projects-button').click();
  await page.locator('#projects-view').waitFor({ state: 'visible' });
}

module.exports = {
  root,
  serverBinary: path.join(root, 'target', 'debug', 'subtexto-core' + suffix),
  browserOptions: { channel: 'chrome', headless: true },
  mediaBinary,
  captureFailure,
  enterEditor,
  enterProjects,
};
