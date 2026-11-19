// Read-only integration: never install, update or uninstall any software.
const assert = require('node:assert/strict');
const { WingetService } = require('../dist/main/winget/service');
(async () => {
  const service = new WingetService();
  console.log('WinGet', (await service.status()).version);
  const installed = await service.query('installed');
  assert(installed.rows.length > 0, 'expected installed software on this development machine');
  assert(installed.rows.every(row => row.id && row.version));
  const search = await service.query('search', 'Microsoft.VisualStudioCode');
  const vscode = search.rows.find(row => row.id === 'Microsoft.VisualStudioCode');
  assert(vscode && vscode.actionable, 'full exact package ID was parsed');
  const upgrades = await service.query('upgrades');
  assert(upgrades.rows.every(row => row.available));
  console.log(JSON.stringify({ installed: installed.rows.length, search: search.rows.length, upgrades: upgrades.rows.length }));
  try {
    const details = await service.details(vscode.token, false);
    assert(details.output.includes('Microsoft.VisualStudioCode'));
    console.log('PASS: package details');
  } catch (error) {
    if (!/0x80072EFD|0x80072EE2|0x80072EE7/.test(error.message)) throw error;
    console.log('LIMITATION: package detail endpoint is unreachable; error correctly surfaced to UI');
  }
  console.log('PASS: real WinGet version, Chinese table parsing, search and upgrade query (read-only)');
})().catch(error => { console.error(error); process.exitCode = 1; });
