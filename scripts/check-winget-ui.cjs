// Full plugin/IPC/UI integration with an isolated profile and a fake WinGet runner.
// Never modifies installed software or requires accepting real source agreements.
const assert = require('node:assert/strict');
const { app, BrowserWindow, dialog, nativeTheme } = require('electron');
// A GUI-launched harness can outlive its parent's output pipe.
for (const stream of [process.stdout, process.stderr]) stream.on('error', error => {
  if (error.code !== 'EPIPE') throw error;
});
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { displayWidth } = require('../dist/main/winget/parser');
const root = path.resolve(__dirname, '..');
app.setPath('userData', fs.mkdtempSync(path.join(os.tmpdir(), 'utools-winget-ui-')));
app.setPath('sessionData', app.getPath('userData'));
app.disableHardwareAcceleration();
app.on('window-all-closed', () => {});
const { registerPluginScheme, registerPluginProtocol } = require('../dist/main/plugins/protocol');
registerPluginScheme();
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(check, message) {
  for (let i = 0; i < 100; i++) { if (await check()) return; await wait(100); }
  throw new Error(message);
}
const format = values => values.map((v, i) => v + ' '.repeat(Math.max(0, [32, 36, 14, 14][i] - displayWidth(v)))).join('');
const sample = [format(['名称', 'Id', '版本', '可用']), '-'.repeat(96), ...[
  ['Visual Studio Code', 'Microsoft.VisualStudioCode', '1.104.2', '1.105.0'],
  ['7-Zip', '7zip.7zip', '25.00', '25.01'],
  ['PowerToys', 'Microsoft.PowerToys', '0.94.0', '0.95.0'],
  ['微信', 'Tencent.WeChat.Universal', '4.1.0', ''],
  ['LibreOffice', 'TheDocumentFoundation.LibreOffice', '25.2.0', '25.8.0'],
].map(format)].join('\n');
app.whenReady().then(async () => {
  let pm, win, resolveInstall, mutations = 0;
  const captures = path.join(root, 'tmp-ui-captures', 'winget'); fs.mkdirSync(captures, { recursive: true });
  try {
    await require('../dist/main/database').initDatabase();
    const service = require('../dist/main/winget/host').getWingetService();
    service.run = async (args, _timeout, onData) => {
      if (args[0] === '--version') return { code: 0, output: 'v1.29.380' };
      if (['list', 'search'].includes(args[0])) return { code: 0, output: sample };
      if (args[0] === 'show') return { code: 0, output: 'Visual Studio Code [Microsoft.VisualStudioCode]\nPublisher: Microsoft\nLicense: MIT\nDescription: Code editing. Redefined.' };
      assert(['install', 'upgrade', 'uninstall'].includes(args[0])); mutations++;
      onData('正在获取软件包…\n此处为测试任务，不会修改本机软件。\n');
      return new Promise(resolve => { resolveInstall = resolve; });
    };
    const { ApiServer } = require('../dist/main/plugins/api-server');
    const gate = new ApiServer({ requestDirGrant: async () => false });
    await assert.rejects(gate.invoke({ id: 'winget', builtin: false }, 'winget.status', {}), /仅供内置/);
    pm = require('../dist/main/plugins/manager').createPluginManager(() => null);
    pm.init(); registerPluginProtocol(id => pm.dirOf(id));
    require('../dist/main/ipc').registerIpc(new (require('../dist/main/store').SettingsStore)(), pm, () => {});
    const item = (await pm.searchPlugins('软件')).find(row => row.pluginId === 'winget');
    assert(item); await pm.handleSelect(item);
    win = require('../dist/main/note-window').getNoteWindow();
    assert(win);
    const evaluate = js => win.webContents.executeJavaScript(js, true);
    await until(() => evaluate('document.querySelectorAll("#results .row").length === 5'), 'plugin did not render installed list');
    assert.equal(await evaluate('document.querySelector("#source-consent").checked'), false);
    await fs.promises.writeFile(path.join(captures, 'installed.png'), (await win.webContents.capturePage()).toPNG());
    await assert.rejects(evaluate('uTools.wingetEnqueue("forged", "uninstall", false)'), /失效/);
    // A different plugin cannot invoke privileged winget capabilities.
    const other = new BrowserWindow({ show: false, webPreferences: { preload: path.join(root, 'dist/preload/launcher.js'), contextIsolation: true, sandbox: false, nodeIntegration: false } });
    await other.loadURL('plugin://timestamp/detail.html');
    await assert.rejects(other.webContents.executeJavaScript('uTools.wingetStatus()'), /来源无效/); other.destroy();
    await evaluate('document.querySelector("#results .actions button").click()');
    await until(() => evaluate('document.querySelector("#viewer-content").textContent.includes("License: MIT")'), 'details failed');
    await evaluate('document.querySelector("#viewer-close").click()');
    // Simulate cancellation and agreement rejection before the accepted test operation.
    dialog.showMessageBox = async () => ({ response: 0, checkboxChecked: false });
    await evaluate('document.querySelector("#results .primary").click()'); await wait(200);
    assert.equal(mutations, 0);
    dialog.showMessageBox = async () => ({ response: 1, checkboxChecked: false });
    await evaluate('document.querySelector("#results .primary").click()');
    await until(() => evaluate('document.querySelector("#status").textContent.includes("未接受")'), 'license rejection not shown');
    assert.equal(mutations, 0);
    dialog.showMessageBox = async options => { assert.equal(options.defaultId, 0); assert.equal(options.checkboxChecked, false); return { response: 1, checkboxChecked: true }; };
    await evaluate('document.querySelector("#results .primary").click()');
    await until(() => mutations === 1, 'job not started');
    await evaluate('document.querySelector("[data-tab=tasks]").click()');
    await until(() => evaluate('document.querySelector("#tasks .badge")?.textContent === "执行中"'), 'job not displayed');
    assert.equal(await evaluate('document.querySelector("#tasks").hidden'), false);
    assert.equal(await evaluate('document.querySelector("#page-title").textContent'), '任务记录');
    await wait(250);
    await fs.promises.writeFile(path.join(captures, 'tasks.png'), (await win.webContents.capturePage()).toPNG());
    // Closing and reopening the plugin must retain the host-owned active job.
    await require('../dist/main/note-window').closeNoteWindow(true);
    assert(service.hasWork());
    resolveInstall({ code: 0, output: '测试安装成功（模拟执行）' });
    await until(() => !service.hasWork(), 'job did not finish');
    await pm.handleSelect(item); win = require('../dist/main/note-window').getNoteWindow();
    await until(() => evaluate('document.querySelectorAll("#results .row").length === 5'), 'reopen failed');
    nativeTheme.themeSource = 'dark'; await wait(200);
    await fs.promises.writeFile(path.join(captures, 'dark.png'), (await win.webContents.capturePage()).toPNG());
    assert.equal(service.snapshot()[0].state, 'succeeded');
    console.log('PASS: plugin discovery, standalone UI, source identity gate, builtin gate, confirmation, license consent, background task and window reopen');
    console.log('UI screenshots:', captures);
  } finally {
    if (resolveInstall) resolveInstall({ code: 0, output: 'finished' });
    pm?.shutdown(); BrowserWindow.getAllWindows().forEach(w => w.destroy());
  }
  app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
