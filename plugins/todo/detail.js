const $ = id => document.getElementById(id), api = window.uTools;
const day = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,"0")}-${String(d.getDate()).padStart(2,"0")}`;
let items = [], tab = "today", undo = null, editing = null, busy = false;
const expanded = new Set();
$("date").value = day();
function status(text, error = false) { $("status").textContent = text; $("status").classList.toggle("error", error); }
function node(tag, text, cls) { const el = document.createElement(tag); if (text) el.textContent = text; if (cls) el.className = cls; return el; }
function button(text, action) { const el = node("button", text); el.disabled = busy; el.onclick = action; return el; }
function render() {
  const today = day();
  const rows = items.filter(t => !t.deletedAt && (tab === "done" ? !!t.completedAt : !t.completedAt && (tab !== "today" || t.plannedDate && t.plannedDate <= today)))
    .sort((a,b) => (a.plannedDate || "9999").localeCompare(b.plannedDate || "9999") || a.createdAt-b.createdAt);
  $("list").replaceChildren();
  if (!rows.length) $("list").append(node("p", "这里暂时没有事项", "empty"));
  for (const item of rows) {
    const isExp = expanded.has(item.id);
    const row = node("div", "", `row ${item.completedAt ? "done" : ""} ${isExp ? "expanded" : ""}`), check = node("input");
    row.dataset.id = item.id;
    check.type = "checkbox"; check.checked = !!item.completedAt; check.disabled = busy; check.setAttribute("aria-label", `${item.completedAt ? "恢复" : "完成"} ${item.title}`);
    check.onchange = () => update(item, { completedAt: check.checked ? Date.now() : null });
    const title = button(item.title, () => edit(item)); title.className = "title"; title.title = item.title;
    row.append(check, title);
    const expBtn = button(isExp ? "收起" : "展开", (e) => {
      e.stopPropagation();
      if (expanded.has(item.id)) expanded.delete(item.id);
      else expanded.add(item.id);
      render();
    });
    expBtn.className = "expand-btn";
    expBtn.title = isExp ? "收起" : "展开全文";
    if (!isExp) expBtn.hidden = true;
    row.append(expBtn);
    row.append(node("small", item.plannedDate ? `${item.plannedDate < today && !item.completedAt ? "逾期 · " : ""}${item.plannedDate}` : "未安排", item.plannedDate < today && !item.completedAt ? "overdue" : ""), button("删除", () => update(item, { deletedAt: Date.now() })));
    $("list").append(row);
  }
  $("undo").hidden = !undo; $("undo").disabled = busy;
  checkOverflow();
}
function checkOverflow() {
  requestAnimationFrame(() => {
    document.querySelectorAll("#list .row").forEach(row => {
      const titleEl = row.querySelector(".title");
      const expBtn = row.querySelector(".expand-btn");
      const id = row.dataset.id;
      const isExp = expanded.has(id);
      if (expBtn) {
        if (isExp) {
          expBtn.hidden = false;
        } else if (titleEl) {
          expBtn.hidden = !(titleEl.scrollWidth > titleEl.clientWidth + 1);
        }
      }
    });
  });
}
window.addEventListener("resize", checkOverflow);
let lastContext = null;
async function refresh() { try {
  items = await api.todoList(); render();
  const ctx = await api.getDetailContext(), data = ctx?.item?.data;
  if (data?.editId && data.requestId !== lastContext && !$("editor").open) {
    lastContext = data.requestId; const item = items.find(t => t.id === data.editId && !t.deletedAt); if (item) edit(item);
  }
} catch(e) { status(`读取失败：${e.message}`, true); } }
async function mutate(action) {
  if (busy) return false; busy = true; $("add").disabled = true; render();
  try { items = await api.todoMutate(action); status("已保存"); return true; }
  catch(e) { status(`保存失败：${e.message}`, true); return false; }
  finally { busy = false; $("add").disabled = false; render(); }
}
async function update(item, patch) {
  const previous = {}; for (const key of Object.keys(patch)) previous[key] = item[key];
  if (await mutate({ type:"update", id:item.id, patch })) { undo = { type:"update", id:item.id, patch:previous }; render(); }
}
$("undo").onclick = async () => { if (undo && await mutate(undo)) { undo = null; render(); } };
document.querySelectorAll("[data-tab]").forEach(b => b.onclick = () => { tab = b.dataset.tab; document.querySelectorAll("[data-tab]").forEach(x => x.setAttribute("aria-pressed", String(x === b))); render(); });
$("today").onclick = () => $("date").value = day();
$("tomorrow").onclick = () => { const d = new Date(); d.setDate(d.getDate()+1); $("date").value = day(d); };
$("unscheduled").onclick = () => $("date").value = "";
$("titles").oninput = () => { const count = $("titles").value.split(/\r?\n/).filter(t=>t.trim()).length; $("add").textContent = count > 1 ? `添加 ${count} 条` : "添加"; };
$("titles").onkeydown = e => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing && !$("titles").value.includes("\n")) { e.preventDefault(); $("add-form").requestSubmit(); } };
$("add-form").onsubmit = async e => { e.preventDefault(); const value = $("titles").value; if(await mutate({type:"add",titles:value.split(/\r?\n/).map(t=>t.trim()).filter(Boolean),plannedDate:$("date").value || null})) { if ($("titles").value === value) $("titles").value=""; $("add").textContent="添加"; } };
function edit(item) { editing = item; $("edit-title").value=item.title; $("edit-date").value=item.plannedDate || ""; $("edit-notes").value=item.notes; $("editor").showModal(); }
$("cancel").onclick = () => $("editor").close();
$("edit-form").onsubmit = async e => { e.preventDefault(); if (await mutate({type:"update",id:editing.id,patch:{title:$("edit-title").value,plannedDate:$("edit-date").value || null,notes:$("edit-notes").value}})) $("editor").close(); };
$("edit-title")?.addEventListener("keydown", e => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); $("edit-form").requestSubmit(); } });
$("window-min")?.addEventListener("click", () => void api.noteWindowMinimize?.());
$("window-max")?.addEventListener("click", () => void api.noteWindowToggleMaximize?.());
$("window-close")?.addEventListener("click", () => void api.closeDetail?.());
api.onNoteWindowState?.(maximized => { const b = $("window-max"); if (b) { b.textContent = maximized ? "❐" : "□"; b.title = maximized ? "还原" : "最大化"; } });
$("refresh").onclick=refresh;
api.onTodoChanged(refresh); window.addEventListener("focus",refresh); setInterval(refresh,60000);
api.onBeforeClose(() => { if(busy || $("titles").value.trim() || $("editor").open) { status("还有未保存的输入，请先保存或清空后关闭",true); return false; } return true; });
refresh();
