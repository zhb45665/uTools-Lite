const { app, BrowserWindow } = require("electron");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const root = path.resolve(__dirname, "..");
const out = path.join(root, "tmp-ui-captures");
const data = fs.mkdtempSync(path.join(os.tmpdir(), "utools-ui-"));
fs.mkdirSync(out, { recursive: true });
app.setPath("userData", data);
app.setPath("sessionData", data);
app.disableHardwareAcceleration();
const { registerPluginScheme, registerPluginProtocol } = require("../dist/main/plugins/protocol");
registerPluginScheme();

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

app.whenReady().then(async () => {
  let pm;
  let launcher;
  try {
    await require("../dist/main/database").initDatabase();
    const windows = require("../dist/main/launcher-window");
    const { SettingsStore } = require("../dist/main/store");
    const store = new SettingsStore();
    windows.createLauncherWindow(store);
    launcher = windows.getLauncherWindow();
    pm = require("../dist/main/plugins/manager").createPluginManager(() => launcher);
    pm.init();
    registerPluginProtocol((id) => pm.dirOf(id));
    require("../dist/main/ipc").registerIpc(store, pm, () => {});
    launcher.show();
    await wait(1200);
    await fs.promises.writeFile(path.join(out, "launcher.png"), (await launcher.webContents.capturePage()).toPNG());

    for (const [query, id] of [["paper", "calc-paper"], ["金额", "amount"], ["时间戳", "timestamp"], ["ocr", "ocr"]]) {
      const item = (await pm.searchPlugins(query)).find((x) => x.pluginId === id);
      if (!item) throw new Error(`missing ${id}`);
      await pm.handleSelect(item);
      await wait(1200);
      const win = BrowserWindow.getAllWindows().find((w) => w.webContents.getURL().startsWith(`plugin://${id}/`));
      if (!win) throw new Error(`window missing ${id}`);
      await fs.promises.writeFile(path.join(out, `${id}.png`), (await win.webContents.capturePage()).toPNG());
      await require("../dist/main/note-window").closeNoteWindow(true);
    }
    console.log(out);
  } catch (error) {
    console.error(error.stack || error);
    process.exitCode = 1;
  } finally {
    pm?.shutdown();
    if (launcher && !launcher.isDestroyed()) launcher.destroy();
    app.exit(process.exitCode || 0);
  }
});
