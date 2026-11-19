/* DOM-only UI. Package identities and all executable arguments stay in the host. */
const $ = id => document.getElementById(id);
const titles = { installed: ["已安装软件", "查看可由 WinGet 源识别的软件，集中管理版本与卸载。"], upgrades: ["可用更新", "逐项检查新版本，确认后加入后台更新队列。"], search: ["发现软件", "从 winget 社区源查找软件，查看详情后选择安装。"], tasks: ["任务记录", "任务串行执行。关闭此窗口后，应用仍会在托盘中继续管理任务。"] };
const actionNames = { install: "安装", upgrade: "更新", uninstall: "卸载" };
const stateNames = { queued: "排队中", running: "执行中", succeeded: "已完成", failed: "失败", canceled: "已取消", interrupted: "上次退出中断" };
let tab = "installed", rows = [], jobs = [], rawOutput = "", generation = 0, busy = false, available = false;
let selectedJob = null, polling = false, disposed = false, taskSignature = "", pendingAction = false;
const consent = () => $("source-consent").checked;
function status(text, error = false) { $("status").textContent = text; $("status").classList.toggle("error", error); }
function node(tag, className, text) { const el = document.createElement(tag); if (className) el.className = className; if (text !== undefined) el.textContent = text; return el; }
function button(label, fn, className = "") { const el = node("button", className, label); el.type = "button"; el.onclick = fn; return el; }
function empty(target, title, text) { const el = node("div", "empty"); el.append(node("div", "symbol", "▦"), node("strong", "", title), node("div", "", text)); target.replaceChildren(el); }
function setBusy(value) {
  busy = value;
  $("refresh").disabled = value;
  $("search-button").disabled = value || !available;
}
function view(title, content, jobId = null) {
  selectedJob = jobId;
  $("viewer-title").textContent = title;
  $("viewer-content").textContent = content || "正在等待 WinGet 输出…";
  if (!$("viewer").open) $("viewer").showModal();
}
async function details(row) {
  view(row.name, "正在读取软件详情及许可信息…");
  try {
    const result = await uTools.wingetDetails(row.token, consent());
    if ($("viewer-title").textContent === row.name && !selectedJob) $("viewer-content").textContent = result.output;
  } catch (error) { $("viewer-content").textContent = error.message; }
}
async function operate(row, action) {
  if (pendingAction) return;
  pendingAction = true; renderRows();
  try {
    const result = await uTools.wingetEnqueue(row.token, action, consent());
    if (!result.canceled) { status(`${row.name} 已加入${actionNames[action]}队列，可在“任务记录”查看进度。`); await pollJobs(); }
  } catch (error) { status(error.message, true); }
  finally { pendingAction = false; renderRows(); }
}
function renderRows() {
  const target = $("results"); target.replaceChildren();
  if (!rows.length) { empty(target, tab === "upgrades" ? "当前没有可用更新" : "没有匹配的软件", tab === "search" ? "尝试输入软件名称或完整包 ID" : "这里只显示 winget 源能够识别的软件"); return; }
  for (const row of rows) {
    const el = node("article", "row");
    const info = node("div", "info");
    info.append(node("div", "name", row.name), node("div", "package-id", row.id));
    const versions = node("div", "version", `${tab === "search" ? "可用版本" : "已安装"} ${row.version}`);
    if (row.available) versions.append(node("span", "available", `  →  ${row.available}`));
    info.append(versions);
    const actions = node("div", "actions");
    const detail = button("详情", () => void details(row)); detail.disabled = !row.actionable; actions.append(detail);
    const active = jobs.some(j => j.package.id === row.id && ["queued", "running"].includes(j.state));
    for (const action of row.actions) {
      const control = button(actionNames[action], () => void operate(row, action), action === "uninstall" ? "danger" : "primary");
      control.disabled = active || pendingAction || !available; actions.append(control);
    }
    if (!row.actionable) info.append(node("div", "version", "包 ID 被截断或不支持，请用完整名称重新查询"));
    if (active) info.append(node("div", "version available", "任务进行中"));
    el.append(node("div", "app-mark", [...row.name][0]?.toUpperCase() || "▦"), info, actions); target.append(el);
  }
}
async function query(refresh = false) {
  if (tab === "tasks") { await pollJobs(); return; }
  if (!available) { await initialize(); return; }
  const text = $("query").value.trim(), currentTab = tab, ticket = ++generation;
  if (tab === "search" && text.length < 2) { rows = []; empty($("results"), "发现你的下一个工具", "输入至少 2 个字符，例如 vscode、7zip 或 PowerToys"); $("result-count").textContent = "winget 社区源"; return; }
  setBusy(true); status("正在查询 WinGet，首次连接软件源可能需要一些时间…");
  rows = []; empty($("results"), "正在查询", "软件清单准备好后会显示在这里");
  try {
    const result = await uTools.wingetQuery(currentTab, text, consent(), refresh);
    if (ticket !== generation) return;
    rows = result.rows; rawOutput = result.output;
    $("result-count").textContent = `${rows.length} 个软件${currentTab === "search" ? " · 最多显示 100 个结果" : " · winget 源"}`;
    $("updated").textContent = `更新于 ${new Date(result.updatedAt).toLocaleTimeString()}`;
    status(""); renderRows();
  } catch (error) {
    if (ticket !== generation) return;
    rows = []; rawOutput = error.message; status(error.message, true);
    $("result-count").textContent = "查询未完成";
    empty($("results"), "暂时无法取得软件列表", "可刷新重试；若提示源协议，请阅读上方提示后选择是否授权。");
  } finally { if (ticket === generation) setBusy(false); }
}
function renderTasks() {
  const target = $("tasks"); target.replaceChildren();
  if (!jobs.length) { empty(target, "还没有任务", "安装、更新和卸载记录会显示在这里"); return; }
  for (const job of [...jobs].reverse()) {
    const row = node("article", "row"), info = node("div", "info"), title = node("div", "name", `${actionNames[job.action]} · ${job.package.name}`);
    title.append(node("span", `badge ${job.state}`, stateNames[job.state] || job.state));
    info.append(title, node("div", "package-id", job.package.id), node("div", "version", new Date(job.createdAt).toLocaleString()));
    const actions = node("div", "actions"); actions.append(button("查看日志", () => view(`${job.package.name} · 执行日志`, job.output, job.id)));
    if (job.state === "queued") actions.append(button("取消排队", async () => { try { await uTools.wingetCancel(job.id); await pollJobs(); } catch (error) { status(error.message, true); } }));
    row.append(info, actions); target.append(row);
  }
}
async function pollJobs() {
  if (polling || disposed) return;
  polling = true;
  try {
    const result = await uTools.wingetJobs(); jobs = result.jobs;
    $("task-count").textContent = jobs.filter(j => ["running", "queued"].includes(j.state)).length;
    const signature = jobs.map(j => `${j.id}:${j.state}`).join("|");
    if (signature !== taskSignature) {
      const hadJobs = !!taskSignature; taskSignature = signature;
      renderTasks(); if (rows.length) renderRows();
      if (hadJobs && jobs.some(j => j.finishedAt > Date.now() - 3000) && tab !== "tasks") status("任务状态已更新；刷新列表可获取最新的软件版本。");
    }
    if (tab === "tasks") $("result-count").textContent = `${jobs.length} 条记录 · 最近 100 条`;
    if (selectedJob && $("viewer").open) {
      const job = jobs.find(j => j.id === selectedJob);
      if (job) { const pre = $("viewer-content"), bottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 30; pre.textContent = job.output || "正在等待 WinGet 输出…"; if (bottom) pre.scrollTop = pre.scrollHeight; }
    }
  } catch (error) { if (tab === "tasks") status(error.message, true); }
  finally { polling = false; }
}
function switchTab(next) {
  tab = next; generation++; setBusy(false); status(""); rows = [];
  document.querySelectorAll("[data-tab]").forEach(el => el.classList.toggle("active", el.dataset.tab === tab));
  $("page-title").textContent = titles[tab][0]; $("description").textContent = titles[tab][1];
  $("query").value = ""; $("query").placeholder = tab === "search" ? "搜索软件名称或包 ID，例如 vscode…" : "筛选软件名称或包 ID…";
  $("results").hidden = tab === "tasks"; $("tasks").hidden = tab !== "tasks"; $("search-form").hidden = tab === "tasks";
  $("updated").textContent = "";
  if (tab === "tasks") { renderTasks(); void pollJobs(); } else void query();
}
async function initialize() {
  setBusy(true);
  try {
    const info = await uTools.wingetStatus(); available = true; $("version").textContent = `WinGet ${info.version}`;
    setBusy(false); await query();
  } catch (error) {
    available = false; $("version").textContent = "WinGet 不可用";
    status(error.message, true); empty($("results"), "需要 WinGet", "在 Microsoft Store 中安装或更新“应用安装程序”，然后点击刷新。");
    setBusy(false);
  }
}
$("minimize").onclick = () => uTools.noteWindowMinimize();
$("maximize").onclick = () => uTools.noteWindowToggleMaximize();
$("close").onclick = () => uTools.closeDetail();
uTools.onNoteWindowState(maximized => { $("maximize").textContent = maximized ? "❐" : "□"; });
$("viewer-close").onclick = () => $("viewer").close();
$("viewer").addEventListener("close", () => { selectedJob = null; });
$("search-form").onsubmit = event => { event.preventDefault(); if (!busy) void query(); };
$("refresh").onclick = () => void query(true);
document.querySelectorAll("[data-tab]").forEach(el => { el.onclick = () => switchTab(el.dataset.tab); });
window.addEventListener("keydown", event => { if (event.key === "Escape" && $("viewer").open) event.stopImmediatePropagation(); }, true);
window.addEventListener("beforeunload", () => { disposed = true; clearInterval(pollTimer); });
const pollTimer = setInterval(() => void pollJobs(), 1500);
(async () => {
  try {
    const ctx = await uTools.getDetailContext();
    const data = ctx?.item?.data || {};
    tab = data.tab in titles ? data.tab : ctx?.value ? "search" : "installed";
    document.querySelectorAll("[data-tab]").forEach(el => el.classList.toggle("active", el.dataset.tab === tab));
    $("page-title").textContent = titles[tab][0]; $("description").textContent = titles[tab][1];
    $("query").value = data.query || ctx?.value || "";
  } catch { /* Default installed view. */ }
  await initialize(); await pollJobs();
})();
