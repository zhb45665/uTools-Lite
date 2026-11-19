import { randomUUID } from "node:crypto";
import { readState, writeState } from "../database";
import { TodoAction, TodoItem } from "../../shared/todo";

export class TodoService {
  constructor(private read = () => readState<{ version: number; items: TodoItem[] }>("todo", "items")?.items ?? [],
    private write = (items: TodoItem[]) => writeState("todo", "items", { version: 1, items }),
    private changed = () => {}) {}
  list(): TodoItem[] { return structuredClone(this.read()); }
  mutate(action: TodoAction): TodoItem[] {
    const items = this.list(), now = Date.now();
    const date = (value: unknown) => {
      if (value === null) return null;
      if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(value) || !Number.isFinite(Date.parse(value)) || new Date(value).toISOString().slice(0, 10) !== value) throw new Error("计划日期无效");
      return value;
    };
    const title = (value: unknown) => {
      if (typeof value !== "string" || !value.trim() || value.trim().length > 300) throw new Error("标题须为 1–300 个字符");
      return value.trim();
    };
    if (action?.type === "add") {
      if (!Array.isArray(action.titles) || !action.titles.length || action.titles.length > 100) throw new Error("每次可添加 1–100 条待办");
      const plannedDate = date(action.plannedDate);
      items.push(...action.titles.map(t => ({ id: randomUUID(), title: title(t), notes: "", plannedDate, completedAt: null, deletedAt: null, createdAt: now, updatedAt: now })));
    } else if (action?.type === "update") {
      const item = items.find(t => t.id === action.id);
      if (!item || !action.patch) throw new Error("待办不存在");
      const p = action.patch;
      if (p.title !== undefined) item.title = title(p.title);
      if (p.notes !== undefined) { if (typeof p.notes !== "string" || p.notes.length > 10000) throw new Error("备注过长"); item.notes = p.notes; }
      if (p.plannedDate !== undefined) item.plannedDate = date(p.plannedDate);
      for (const key of ["completedAt", "deletedAt"] as const) {
        if (p[key] !== undefined) { if (p[key] !== null && (typeof p[key] !== "number" || !Number.isFinite(p[key]) || p[key]! <= 0)) throw new Error("状态无效"); item[key] = p[key] === null ? null : now; }
      }
      item.updatedAt = now;
    } else throw new Error("未知待办操作");
    this.write(items);
    this.changed();
    return items;
  }
}
