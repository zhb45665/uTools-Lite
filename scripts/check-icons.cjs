const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { app, shell, nativeImage } = require('electron');
// Optional module path allows the same checks against a packaged app.asar.
const icons = require(process.argv[2] ? path.resolve(process.argv[2]) : '../dist/main/file-index/icon-service');
app.whenReady().then(async () => {
  const output = path.resolve(__dirname, '../dist/icon-check');
  fs.mkdirSync(output, { recursive: true });
  try {
    const shortcut = path.join(output, 'test-shortcut.lnk');
    assert(shell.writeShortcutLink(shortcut, { target: process.execPath }));
    const request = icons.getIconUrl(shortcut);
    assert.equal(icons.getIconUrl(shortcut), request, 'duplicate requests share work');
    const url = await request;
    assert(url && !nativeImage.createFromDataURL(url).isEmpty());
    assert.equal(await icons.getIconUrl(shortcut), url, 'successful icon cached');
    const missing = path.join(output, 'created-later.lnk');
    if (fs.existsSync(missing)) fs.unlinkSync(missing);
    assert.equal(await icons.getIconUrl(missing), null);
    assert(shell.writeShortcutLink(missing, { target: process.execPath }));
    assert(await icons.getIconUrl(missing), 'missing icon must be retried');
    assert.equal(await icons.getIconUrl('bad\npath'), null);
    const samples = [
      ['folder', output], ['drive', 'C:\\'],
      ['clash', 'C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Clash Verge.lnk'],
      ['calc', 'C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\LibreOffice\\LibreOffice Calc.lnk'],
      ['cloudwan', 'C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\AppEx CloudWAN\\CloudWAN.lnk'],
    ];
    const collected = new Map();
    for (const [name, target] of samples) {
      if (!fs.existsSync(target)) continue;
      const value = await icons.getIconUrl(target);
      assert(value, name + ' has an icon');
      collected.set(name, value);
      fs.writeFileSync(path.join(output, name + '.png'), nativeImage.createFromDataURL(value).toPNG());
      console.log('PASS:', name);
    }
    assert.notEqual(collected.get('folder'), collected.get('drive'), 'folders must not reuse drive icons');
    const shellUrl = await icons.getIconUrl('shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App');
    if (shellUrl) fs.writeFileSync(path.join(output, 'shell.png'), nativeImage.createFromDataURL(shellUrl).toPNG());
    console.log('Shell calculator:', shellUrl ? 'extracted' : 'not registered');
    console.log('PASS: shortcuts, cache isolation, deduplication and retry after missing path');
  } finally { icons.killIcons(); }
  app.quit();
}).catch(error => { console.error(error); icons.killIcons(); app.exit(1); });
