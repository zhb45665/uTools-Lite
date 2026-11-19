import { useEffect, useState } from "react";
import { localDate, todayTodos, TodoItem } from "../shared/todo";

export function TodayTodos({ onOpen }: { onOpen: (id?: string) => void }) {
  const [items, setItems] = useState<TodoItem[]>([]);
  const [error, setError] = useState("");
  const [ready, setReady] = useState(false);
  const [title, setTitle] = useState("");
  const [adding, setAdding] = useState(false);
  const [busy, setBusy] = useState(false);
  const [undo, setUndo] = useState<string | null>(null);
  const [today, setToday] = useState(localDate());
  const [filter, setFilter] = useState("today");
  const [customDate, setCustomDate] = useState(localDate());
  const [plannedDate, setPlannedDate] = useState(localDate());
  const [expandedIds, setExpandedIds] = useState<Set<string>>(new Set());
  const [overflowIds, setOverflowIds] = useState<Set<string>>(new Set());
  function offsetDate(offset: number) {
    const date = new Date(`${today}T12:00:00`);
    date.setDate(date.getDate() + offset);
    return localDate(date);
  }
  const selectedDate = filter === "tomorrow" ? offsetDate(1) : filter === "later" ? offsetDate(2) : filter === "date" ? customDate : today;
  useEffect(() => {
    let live = true;
    const refresh = () => { setToday(localDate()); window.launcher.todoList().then(value => { if (live) { setItems(value); setReady(true); setError(""); } }).catch(() => { if (live) setError("待办读取失败，请重新打开或重试"); }); };
    refresh();
    const off = window.launcher.onTodoChanged(refresh), show = window.launcher.onShow(refresh);
    window.addEventListener("focus", refresh);
    const timer = window.setInterval(refresh, 60000);
    return () => { live = false; off(); show(); window.clearInterval(timer); window.removeEventListener("focus", refresh); };
  }, []);
  const rows = filter === "today" ? todayTodos(items, today) : items
    .filter(t => !t.deletedAt && !t.completedAt && (filter === "all" || t.plannedDate === selectedDate))
    .sort((a,b) => (a.plannedDate || "9999").localeCompare(b.plannedDate || "9999") || a.createdAt - b.createdAt);
  const dateLabel = (value: string | null) => !value ? "未安排" : value < today ? `逾期 · ${value}` : value === today ? "今天" : value === offsetDate(1) ? "明天" : value === offsetDate(2) ? "后天" : value;
  useEffect(() => {
    const check = () => {
      const rowsEl = document.querySelectorAll<HTMLElement>(".today-row");
      const next = new Set<string>();
      rowsEl.forEach(row => {
        const textEl = row.querySelector<HTMLElement>(".today-title-text");
        const id = row.getAttribute("data-id");
        if (textEl && id) {
          if (textEl.scrollWidth > textEl.clientWidth + 1) {
            next.add(id);
          }
        }
      });
      setOverflowIds(prev => {
        if (prev.size === next.size && [...prev].every(k => next.has(k))) return prev;
        return next;
      });
    };
    const af = requestAnimationFrame(check);
    window.addEventListener("resize", check);
    return () => { cancelAnimationFrame(af); window.removeEventListener("resize", check); };
  }, [rows]);
  async function complete(id: string, completed: boolean) {
    setBusy(true);
    try { setItems(await window.launcher.todoMutate({ type: "update", id, patch: { completedAt: completed ? Date.now() : null } })); setUndo(completed ? id : null); setError(""); }
    catch { setError("保存失败，事项未更改，请重试"); } finally { setBusy(false); }
  }
  return <section className="today-panel" aria-label="待办事项">
    <header><h2>待办事项 <small>{ready ? `${rows.length} 项未完成` : "正在读取…"}</small></h2><button onClick={() => { if (!adding) setPlannedDate(selectedDate); setAdding(!adding); }}>＋ 添加</button></header>
    <div className="todo-filters" role="group" aria-label="按计划日期筛选">
      {[["today", "今天"], ["tomorrow", "明天"], ["later", "后天"], ["all", "全部未完成"]].map(([value,label]) => <button key={value} aria-pressed={filter === value} onClick={() => setFilter(value)}>{label}</button>)}
      <label className={filter === "date" ? "active" : ""}>指定日期 <input type="date" aria-label="筛选日期" value={customDate} onClick={() => setFilter("date")} onChange={e => { setCustomDate(e.target.value); setFilter("date"); }} /></label>
      {filter === "today" && <small>含逾期事项</small>}
    </div>
    {error && <p role="alert">{error}</p>}
    <div className="today-scroll" role="region" aria-label="筛选后的待办列表" tabIndex={0}>
    {rows.map(item => {
      const isExpanded = expandedIds.has(item.id);
      const canToggle = isExpanded || overflowIds.has(item.id);
      return (
        <div className={`today-row ${isExpanded ? "expanded" : ""}`} data-id={item.id} key={item.id}>
          <input type="checkbox" aria-label={`完成 ${item.title}`} disabled={busy} checked={false} onChange={() => void complete(item.id, true)} />
          <button className={`today-title ${isExpanded ? "expanded" : ""}`} title={item.title} onClick={() => onOpen(item.id)}>
            <span className="today-title-text">{item.title}</span>
          </button>
          {canToggle && (
            <button
              type="button"
              className="today-expand-btn"
              aria-label={isExpanded ? "收起" : "展开全文"}
              title={isExpanded ? "收起" : "展开全文"}
              onClick={(e) => {
                e.stopPropagation();
                setExpandedIds(prev => {
                  const next = new Set(prev);
                  if (next.has(item.id)) next.delete(item.id);
                  else next.add(item.id);
                  return next;
                });
              }}
            >
              {isExpanded ? "收起" : "展开"}
            </button>
          )}
          <small className={`today-badge ${item.plannedDate && item.plannedDate < today ? "overdue" : item.plannedDate === today ? "is-today" : ""}`}>{dateLabel(item.plannedDate)}</small>
        </div>
      );
    })}
    {ready && !rows.length && <p className="today-empty">{filter === "all" ? "没有未完成事项" : !selectedDate ? "请选择要查看的日期" : "这一天没有未完成事项，可以添加新的安排"}</p>}
    </div>
    {adding && <form className="today-add" onSubmit={async e => {
      e.preventDefault(); if (!title.trim() || busy) return; setBusy(true);
      try { setItems(await window.launcher.todoMutate({ type: "add", titles: [title], plannedDate: plannedDate || null })); setTitle(""); setAdding(false); setError(""); if (plannedDate) { setCustomDate(plannedDate); setFilter(plannedDate === today ? "today" : "date"); } else setFilter("all"); }
      catch { setError("添加失败，请重试"); } finally { setBusy(false); }
    }}><input aria-label="要做的事" placeholder="要做什么？" maxLength={300} value={title} onChange={e => setTitle(e.target.value)} />
      <label>计划日期 <input type="date" aria-label="新待办计划日期" value={plannedDate} onChange={e => setPlannedDate(e.target.value)} /></label>
      <div className="todo-date-shortcuts">{[[0,"今天"],[1,"明天"],[2,"后天"]].map(([offset,label]) => <button type="button" key={offset} onClick={() => setPlannedDate(offsetDate(Number(offset)))}>{label}</button>)}<button type="button" onClick={() => setPlannedDate("")}>未安排</button></div>
      <button disabled={busy || !title.trim()}>保存</button></form>}
    <footer><span>{undo && <button disabled={busy} onClick={() => void complete(undo, false)}>撤销刚才的完成</button>}</span><button onClick={() => onOpen()}>查看全部 →</button></footer>
  </section>;
}
