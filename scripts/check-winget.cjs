const { test } = require('node:test');
const assert = require('node:assert/strict');
const { WingetService } = require('../dist/main/winget/service');
const { parsePackages, displayWidth } = require('../dist/main/winget/parser');

const pad = (s, width) => s + ' '.repeat(Math.max(0, width - displayWidth(s)));
function table(rows, chinese = false) {
  const format = row => row.map((s, i) => pad(s, [30, 28, 14, 14][i])).join('');
  return [format(chinese ? ['名称', 'Id', '版本', '可用'] : ['Name', 'Id', 'Version', 'Available']), '-'.repeat(86), ...rows.map(format)].join('\r\n');
}
const sample = table([['工具箱', 'Vendor.Tool', '1.0', '2.0'], ['Editor', 'Vendor.Editor', '3.0', '']], true);
const tick = () => new Promise(resolve => setImmediate(resolve));
async function settle(service) { for (let i = 0; i < 30 && service.hasWork(); i++) await tick(); assert.equal(service.hasWork(), false); }
function fake(onMutation = async () => ({ code: 0, output: 'installed' })) {
  const calls = [];
  const run = async (args, timeout, onData) => {
    calls.push(args);
    if (args[0] === '--version') return { code: 0, output: 'v1.29.380' };
    if (args[0] === 'search' || args[0] === 'list') return { code: 0, output: sample };
    if (args[0] === 'show') return { code: 0, output: 'License: MIT' };
    return onMutation(args, onData);
  };
  return { run, calls };
}
test('parses Chinese display widths, spaces in names, ANSI and blank update cells', () => {
  const parsed = parsePackages('\x1b[?25l\r /\r\n' + table([['中文 App Name', 'Vendor.Tool', '1.0', '2.0'], ['Text Editor', 'Vendor.Editor', '> 3.0', '']], true));
  assert.equal(parsed.tableFound, true);
  assert.deepEqual(parsed.packages.map(r => [r.name, r.id, r.version, r.available]), [['中文 App Name', 'Vendor.Tool', '1.0', '2.0'], ['Text Editor', 'Vendor.Editor', '> 3.0', '']]);
});
test('does not allow operations on truncated or malformed IDs', () => {
  const rows = parsePackages(table([['App', 'Vendor.Long…', '1.0', ''], ['App', 'bad;command', '1.0', '']])).packages;
  assert.equal(rows.length, 2); assert(rows.every(r => !r.actionable));
  assert.equal(parsePackages('Failed to connect to source').tableFound, false);
});
test('queries use argument arrays, exact source, explicit consent and a cache', async () => {
  const f = fake(), service = new WingetService(f.run);
  const first = await service.query('search', 'hello & whoami');
  assert.equal(first.rows.length, 2);
  assert.deepEqual(f.calls[1], ['search', '--query', 'hello & whoami', '--count', '100', '--source', 'winget', '--disable-interactivity']);
  assert.equal(await service.query('search', 'hello & whoami'), first);
  await service.query('upgrades', '', true);
  assert(f.calls.at(-1).includes('--upgrade-available'));
  assert(f.calls.at(-1).includes('--accept-source-agreements'));
  await assert.rejects(service.query('search', '--override'), /无效/);
  await assert.rejects(service.query('other'), /不支持/);
});
test('queries expose network/consent/parse failures and distinguish no matches', async () => {
  for (const result of [{ code: 5, output: 'source agreement required' }, { code: 0, output: 'unrecognised table' }]) {
    const service = new WingetService(async args => args[0] === '--version' ? { code: 0, output: 'v1.29.0' } : result);
    await assert.rejects(service.query('installed'));
  }
  const service = new WingetService(async args => args[0] === '--version' ? { code: 0, output: 'v1.29.0' } : { code: 0x8a150014, output: 'No installed package found matching input criteria.' });
  assert.deepEqual((await service.query('installed')).rows, []);
});
test('missing and old WinGet produce actionable errors', async () => {
  await assert.rejects(new WingetService(async () => ({ code: 1, output: '' })).status(), /应用安装程序/);
  await assert.rejects(new WingetService(async () => ({ code: 0, output: 'v1.5.0' })).status(), /1.6/);
});
test('host-issued identity and action allowlist protect package operations', async () => {
  const f = fake(), service = new WingetService(f.run);
  const { rows } = await service.query('installed');
  await assert.rejects(service.enqueue('Vendor.Tool', 'uninstall', false, false), /失效/);
  await assert.rejects(service.enqueue(rows[0].token, 'install', false, true), /不支持/);
  await assert.rejects(service.enqueue(rows[0].token, 'upgrade', false, false), /许可/);
  await assert.rejects(service.enqueue(rows[1].token, 'upgrade', false, true), /不支持/);
  assert(!f.calls.some(args => ['install', 'upgrade', 'uninstall'].includes(args[0])));
});
test('jobs are serialized, duplicate package actions rejected, queued jobs cancelable', async () => {
  let finish;
  const f = fake((_args, onData) => { onData('Downloading…'); return new Promise(resolve => { finish = resolve; }); });
  const saved = [], service = new WingetService(f.run, async jobs => { saved.push(jobs); });
  const { rows } = await service.query('installed');
  await service.enqueue(rows[0].token, 'upgrade', true, true); await tick();
  const second = await service.enqueue(rows[1].token, 'uninstall', false, false);
  await assert.rejects(service.enqueue(rows[0].token, 'uninstall', false, false), /已有/);
  assert.equal(service.snapshot()[0].state, 'running');
  assert.equal(service.snapshot()[1].state, 'queued');
  assert.match(service.snapshot()[0].output, /Downloading/);
  await assert.rejects(service.cancel(service.snapshot()[0].id), /只能取消/);
  await service.cancel(second.id);
  finish({ code: 0, output: 'done' }); await settle(service);
  assert.deepEqual(service.snapshot().map(j => j.state), ['succeeded', 'canceled']);
  const args = f.calls.find(a => a[0] === 'upgrade');
  assert.deepEqual(args, ['upgrade', '--id', 'Vendor.Tool', '--exact', '--source', 'winget', '--disable-interactivity', '--accept-source-agreements', '--accept-package-agreements']);
  assert.equal(saved.at(-1)[0].state, 'succeeded');
});
test('one failed installer does not block the next job and terminal output is retained', async () => {
  const f = fake(async args => ({ code: args[2] === 'Vendor.Tool' ? 5 : 0, output: 'installer result' }));
  const service = new WingetService(f.run), { rows } = await service.query('installed');
  await service.enqueue(rows[0].token, 'uninstall', false, false);
  await service.enqueue(rows[1].token, 'uninstall', false, false);
  await settle(service);
  assert.deepEqual(service.snapshot().map(j => j.state), ['failed', 'succeeded']);
  assert.match(service.snapshot()[0].output, /0x00000005/);
  assert(f.calls.filter(a => a[0] === 'uninstall').every(a => !a.includes('--accept-package-agreements')));
});
test('history is recovered as interrupted and never automatically replayed', async () => {
  const f = fake(), service = new WingetService(f.run, undefined, [{ id: 'old', package: { id: 'Vendor.Tool' }, state: 'running', output: 'last log' }, { id: 'queued', package: { id: 'Vendor.Editor' }, state: 'queued', output: '' }]);
  assert(service.snapshot().every(j => j.state === 'interrupted'));
  assert.equal(service.hasWork(), false); assert.equal(f.calls.length, 0);
});
test('cannot launch an installer if task persistence fails', async () => {
  const f = fake(), service = new WingetService(f.run, async () => { throw new Error('disk full'); });
  const { rows } = await service.query('installed');
  await assert.rejects(service.enqueue(rows[0].token, 'uninstall', false, false), /disk full/);
  assert.equal(service.hasWork(), false);
  assert(!f.calls.some(args => args[0] === 'uninstall'));
});

test('.NET upgrades preserve selected architecture and ambiguous entries never execute', async () => {
  for (const arch of ['x86', 'x64', 'arm64', 'unknown']) {
    const calls = [];
    const name = `Desktop Runtime (${arch})`;
    const service = new WingetService(async args => {
      calls.push(args);
      if (args[0] === '--version') return { code: 0, output: 'v1.29.0' };
      if (args[0] === 'list') return { code: 0, output: table([[name, 'Microsoft.DotNet.Runtime.8', '8.0.30', '8.0.32']]) };
      return { code: 0, output: 'done' };
    });
    const { rows } = await service.query('upgrades');
    await service.enqueue(rows[0].token, 'upgrade', false, true);
    await settle(service);
    const mutation = calls.find(a => a[0] === 'upgrade');
    if (arch === 'unknown') {
      assert.equal(mutation, undefined);
      assert.equal(service.snapshot()[0].state, 'failed');
    } else {
      assert.equal(mutation[mutation.indexOf('--architecture') + 1], arch);
      assert(!mutation.includes('--name'));
      await service.enqueue(rows[0].token, 'uninstall', false, false);
      await settle(service);
      const uninstall = calls.find(a => a[0] === 'uninstall');
      assert.equal(uninstall, undefined);
      assert.equal(service.snapshot().at(-1).state, 'failed');
    }
  }
});
