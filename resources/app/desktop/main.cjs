'use strict';

const path = require('node:path');
const { app, BrowserWindow, dialog, Menu } = require('electron');
const { createStudioServer } = require('../server.cjs');

let window;
let server;
let origin;
let quitting = false;

function openWindow() {
  Menu.setApplicationMenu(null);
  window = new BrowserWindow({
    title: 'Subtexto',
    icon: path.join(__dirname, '..', 'public', 'assets', 'icon.png'),
    width: 1440, height: 940, minWidth: 760, minHeight: 600,
    backgroundColor: '#101016',
    show: false,
    webPreferences: { contextIsolation: true, nodeIntegration: false, sandbox: true, webSecurity: true },
  });
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  window.webContents.on('will-navigate', (event, url) => {
    if (new URL(url).origin !== origin) event.preventDefault();
  });
  window.webContents.session.on('will-download', (_, item) => {
    item.setSaveDialogOptions({ title: 'Guardar exportación', defaultPath: path.join(app.getPath('downloads'), item.getFilename()) });
  });
  window.once('ready-to-show', () => window.show());
  window.on('closed', () => { window = null; });
  return window.loadURL(origin);
}

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', () => {
    if (window?.isMinimized()) window.restore();
    window?.focus();
  });
  app.whenReady().then(async () => {
    server = await createStudioServer({ storage: path.join(app.getPath('userData'), 'studio') });
    await new Promise((resolve, reject) => {
      server.once('error', reject);
      server.listen(41631, '127.0.0.1', resolve);
    });
    origin = 'http://127.0.0.1:41631';
    await openWindow();
  }).catch((error) => {
    dialog.showErrorBox('Subtexto no pudo iniciarse', error.code === 'EADDRINUSE'
      ? 'El puerto 41631 está ocupado. Cierra el proceso que lo usa y vuelve a abrir Subtexto.'
      : error.message);
    app.quit();
  });
  app.on('activate', () => { if (origin && !window) openWindow(); });
  app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
  app.on('before-quit', () => {
    if (quitting) return;
    quitting = true;
    server?.close();
    server?.closeAllConnections();
  });
}
