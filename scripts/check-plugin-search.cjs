const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { app } = require("electron");
for (const stream of [process.stdout, process.stderr]) stream.on("error", error => {
  if (error.code !== "EPIPE") throw error;
});

app.setPath("userData", fs.mkdtempSync(path.join(os.tmpdir(), "utools-plugin-search-")));
app.disableHardwareAcceleration();

(async () => {
  await app.whenReady();
  await require("../dist/main/database").initDatabase();
  const pm = require("../dist/main/plugins/manager").createPluginManager(() => null);
  try {
    pm.init();
    const cases = [
      ["jsgz", "calc-paper"],
      ["计算", "calc-paper"],
      ["calc", "calc-paper"],
      ["稿纸", "calc-paper"],
      ["计算稿纸", "calc-paper"],
      ["mmb", "password"],
      ["wzsb", "ocr"],
      ["时间戳", "timestamp"],
      ["大小写转换", "amount"],
    ];
    for (const [query, pluginId] of cases) {
      const results = await pm.searchPlugins(query);
      assert(results.some((item) => item.pluginId === pluginId), `${query} did not find ${pluginId}`);
      assert(!results.some(item => item.id.endsWith(":error")), `${query} returned an error`);
    }
    for (const keyword of ["计算", "calc"]) {
      const results = await pm.searchPlugins(`${keyword} 2+3*4`);
      assert.equal(results[0].raw.data.result, 14);
    }
    assert.equal(pm.matchQuery("计算器"), null);
    const named = await pm.searchPlugins("计算稿纸");
    assert.equal(named[0].raw.value, "");
    assert.equal(named[0].raw.data.expr, undefined);
    // Audit every advertised keyword, not just pinyin/name discovery.
    for (const info of pm.list()) {
      for (const keyword of info.keywords) {
        const results = await pm.searchPlugins(keyword);
        assert(results.some(item => item.pluginId === info.id && !item.id.endsWith(":error")), `${info.id}: ${keyword} has no entry`);
      }
    }
    const original = pm.ensureLoaded;
    try {
      pm.ensureLoaded = async () => ({ call: async () => ({ items: [] }) });
      assert.equal((await pm.searchPlugins("calc"))[0].id, "plugin:calc-paper:home");
      assert.deepEqual(await pm.searchPlugins("calc no-result"), []);
    } finally { pm.ensureLoaded = original; }
    console.log(JSON.stringify(cases));
    console.log("PASS: plugin search covers names, descriptions, keywords, pinyin and initials");
  } finally {
    pm.shutdown();
    app.quit();
  }
})().catch((error) => {
  console.error(error);
  app.exit(1);
});
