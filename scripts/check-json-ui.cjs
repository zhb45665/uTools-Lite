const assert = require('node:assert/strict');
const { app, BrowserWindow, nativeTheme } = require('electron');
const fs = require('node:fs'), os = require('node:os'), path = require('node:path');
app.setPath('userData', fs.mkdtempSync(path.join(os.tmpdir(), 'utools-json-')));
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
app.whenReady().then(async () => {
  let pm;
  try {
    await require('../dist/main/database').initDatabase();
    pm = require('../dist/main/plugins/manager').createPluginManager(() => null);
    pm.init(); registerPluginProtocol(id => pm.dirOf(id));
    require('../dist/main/ipc').registerIpc(new (require('../dist/main/store').SettingsStore)(), pm, () => {});
    for (const keyword of ['json', 'JSON', 'JSON处理', 'JSON格式化', '格式化']) {
      assert((await pm.searchPlugins(keyword)).some(row => row.pluginId === 'json' && !row.id.endsWith(':error')));
    }
    const open = async text => {
      const row = (await pm.searchPlugins('json ' + text)).find(row => row.pluginId === 'json');
      assert(row); await pm.handleSelect(row);
    };
    const raw = '{"id":9223372036854775807,"name":"张三","items":[true,null],"a":1,"a":2}';
    await open(raw);
    const win = require('../dist/main/note-window').getNoteWindow();
    const ui = code => win.webContents.executeJavaScript(code, true);
    await until(() => ui('document.querySelector("#status")?.textContent.includes("重复键")'), 'initial context / worker failed');
    await ui('document.querySelector("[data-action=format]").click()');
    await until(() => ui('document.querySelector("#output").value.includes("9223372036854775807")'), 'format failed');
    const captures = path.join(__dirname, '../tmp-ui-captures/json'); fs.mkdirSync(captures, { recursive: true });
    nativeTheme.themeSource = 'light'; await wait(200);
    fs.writeFileSync(path.join(captures, 'light.png'), (await win.webContents.capturePage()).toPNG());
    nativeTheme.themeSource = 'dark'; await wait(200);
    fs.writeFileSync(path.join(captures, 'dark.png'), (await win.webContents.capturePage()).toPNG());
    // Exercise real renderer -> preload -> host permission path without touching system clipboard.
    const originalCapability = pm.detailCapability.bind(pm); let copied;
    pm.detailCapability = async (id, method, params) => {
      if (id === 'json' && method === 'clipboard.write') { copied = params.text; return { ok: true }; }
      if (id === 'json' && method === 'clipboard.read') return { text: '{"clipboard":true}' };
      return originalCapability(id, method, params);
    };
    await ui('document.querySelector("#copy").click()');
    await until(() => Boolean(copied), 'copy failed'); assert(copied.includes('9223372036854775807'));
    await open('{"new":true}');
    await until(() => ui('!document.querySelector("#incoming").hidden'), 'context update missing');
    assert.equal(await ui('document.querySelector("#input").value'), raw);
    await ui('document.querySelector("#accept").click()');
    assert.equal(await ui('document.querySelector("#input").value'), '{"new":true}');
    await ui('document.querySelector("#undo").click()');
    assert.equal(await ui('document.querySelector("#input").value'), raw);
    await ui('document.querySelector("#paste").click()');
    await until(() => ui('document.querySelector("#input").value.includes("clipboard")'), 'paste failed');
    await ui('document.querySelector("#clear").click(); document.querySelector("#undo").click()');
    assert.equal(await ui('document.querySelector("#input").value'), '{"clipboard":true}');
    await ui('document.querySelector("#input").value="{bad}"; document.querySelector("#input").dispatchEvent(new Event("input"))');
    await until(() => ui('!document.querySelector("#locate").hidden'), 'error missing');
    assert.equal(await ui('document.querySelector("#output").value'), '');
    assert.equal(await ui('document.querySelector("#copy").disabled'), true);
    await ui('document.querySelector("#locate").click()');
    assert.equal(await ui('document.querySelector("#input").selectionStart'), 1);
    win.setSize(680, 720); await wait(200);
    assert.equal(await ui('getComputedStyle(document.querySelector("main")).gridTemplateColumns.split(" ").length'), 1);
    fs.writeFileSync(path.join(captures, 'narrow.png'), (await win.webContents.capturePage()).toPNG());
    await ui('document.querySelector("#close").click()');
    await until(() => win.isDestroyed(), 'window close failed');
    console.log('PASS: JSON search, worker, precision, context updates, clipboard, undo, errors and responsive layout');
  } finally { pm?.shutdown(); BrowserWindow.getAllWindows().forEach(win => win.destroy()); app.quit(); }
}).catch(error => { console.error(error); app.exit(1); });
