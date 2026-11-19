export interface TodoItem {
  id: string;
  title: string;
  notes: string;
  plannedDate: string | null;
  completedAt: number | null;
  createdAt: number;
  updatedAt: number;
  deletedAt: number | null;
}
export type TodoAction = { type: "add"; titles: string[]; plannedDate: string | null } | { type: "update"; id: string; patch: Partial<Pick<TodoItem, "title" | "notes" | "plannedDate" | "completedAt" | "deletedAt">> };
export function localDate(date = new Date()): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}
export function todayTodos(items: TodoItem[], today = localDate()) {
  return items.filter(t => !t.deletedAt && !t.completedAt && t.plannedDate && t.plannedDate <= today)
    .sort((a, b) => a.plannedDate!.localeCompare(b.plannedDate!) || a.createdAt - b.createdAt);
}
