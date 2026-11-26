const $ = (id) => document.getElementById(id);
const input = $("input"), output = $("output");
let sequence = 0, timer, previous = null, pending = null, errorPosition = null, contextRevision = 0;
const worker = new Worker("worker.js");
function status(message, kind = "") { $("status").textContent = message; $("status").className = kind; }
function updatePosition() {
  const lines = input.value.slice(0, input.selectionStart).split(/\r\n|\r|\n/);
  $("input-meta").textContent = `${input.value.length.toLocaleString()} 字符 · 第 ${lines.length} 行，第 ${lines[lines.length - 1].length + 1} 列`;
}
function invalidate() {
  clearTimeout(timer); sequence++; output.value = ""; $("copy").disabled = true;
  $("output-meta").textContent = "保留数字精度、键顺序与重复键";
  $("locate").hidden = true; errorPosition = null;
}
function changed() {
  invalidate();
  updatePosition();
  if (!input.value.trim()) { status("输入文本后自动校验"); return; }
  if (input.value.length > 100000) { status("较大文本，请点击校验或格式化"); return; }
  status("等待校验…"); timer = setTimeout(() => run("validate"), 350);
}
function replace(text) {
  previous = input.value; $("undo").disabled = false; input.value = text;
  input.setSelectionRange(0, 0); input.scrollLeft = 0; input.scrollTop = 0;
  changed(); input.focus();
}
function run(action) {
  invalidate(); status("处理中…");
  worker.postMessage({ id: sequence, text: input.value, action, indent: Number($("indent").value) });
}
worker.onmessage = ({ data }) => {
  if (data.id !== sequence) return;
  if (data.error) {
    const e = data.error; errorPosition = e.position;
    $("locate").hidden = !Number.isInteger(errorPosition);
    status(`${e.message}${e.line ? `（第 ${e.line} 行，第 ${e.column} 列）` : ""}`, "error"); return;
  }
  if (data.output !== null) {
    output.value = data.output; $("copy").disabled = false;
    $("output-meta").textContent = `${data.output.length.toLocaleString()} 字符`;
  }
  status(data.duplicates ? `校验通过；发现 ${data.duplicates} 个重复键，已完整保留` : data.output === null ? "JSON 校验通过" : "处理完成", data.duplicates ? "warning" : "");
};
worker.onerror = () => { invalidate(); status("处理线程异常，请关闭并重新打开工具", "error"); };
input.addEventListener("input", changed);
for (const event of ["click", "keyup", "select"]) input.addEventListener(event, updatePosition);
document.querySelectorAll("[data-action]").forEach(button => button.onclick = () => run(button.dataset.action));
$("indent").onchange = () => { if (input.value.trim()) run("format"); };
$("clear").onclick = () => replace("");
$("undo").onclick = () => { if (previous !== null) { input.value = previous; previous = null; $("undo").disabled = true; changed(); } };
$("example").onclick = () => replace('{"name":"张三","id":9223372036854775807,"enabled":true,"tags":["本地","JSON"],"extra":null}');
$("paste").onclick = async () => {
  const revision = sequence;
  try {
    const text = await uTools.getClipboardText();
    if (revision !== sequence) { offer(text); return; }
    replace(text);
  } catch { status("读取剪贴板失败，请直接粘贴", "error"); }
};
$("copy").onclick = async () => { try { await uTools.copyText(output.value); status("已复制结果"); } catch { status("复制失败，请选中结果手动复制", "error"); } };
$("locate").onclick = () => { input.focus(); input.setSelectionRange(errorPosition, errorPosition + 1); };
function offer(text) {
  if (typeof text !== "string" || !text || text === input.value) return;
  if (!input.value) { replace(text); return; }
  pending = text; $("incoming").hidden = false;
}
$("accept").onclick = () => { replace(pending); pending = null; $("incoming").hidden = true; };
$("dismiss").onclick = () => { pending = null; $("incoming").hidden = true; };
function receiveContext(ctx) { offer(ctx?.item?.data?.value ?? ctx?.value); }
uTools.onDetailContextChanged(ctx => { contextRevision++; receiveContext(ctx); });
const initialRevision = contextRevision;
uTools.getDetailContext().then(ctx => { if (initialRevision === contextRevision) receiveContext(ctx); }).catch(() => status("搜索内容读取失败，可以直接粘贴", "error"));
$("min").onclick = () => void uTools.noteWindowMinimize();
$("max").onclick = () => void uTools.noteWindowToggleMaximize();
$("close").onclick = () => void uTools.closeDetail();
uTools.onNoteWindowState(maximized => { $("max").textContent = maximized ? "❐" : "□"; $("max").setAttribute("aria-label", maximized ? "还原" : "最大化"); });
document.addEventListener("keydown", event => { if ((event.ctrlKey || event.metaKey) && event.key === "Enter") { event.preventDefault(); run("format"); } });
