import fs from "node:fs";
import path from "node:path";
import { app, dialog } from "electron";
import { writeAtomic } from "../plugins/atomic-file";
import { WingetService, Job } from "./service";

let instance: WingetService | null = null;
export function getWingetService(): WingetService {
  if (instance) return instance;
  const file = path.join(app.getPath("userData"), "winget", "tasks.json");
  let history: Job[] = [];
  try {
    const value = JSON.parse(fs.readFileSync(file, "utf8"));
    if (Array.isArray(value)) history = value.filter(j => j && typeof j.id === "string" && j.package && typeof j.package.id === "string" && typeof j.output === "string");
  } catch { /* Fresh install or damaged history: never replay operations. */ }
  let writes = Promise.resolve();
  instance = new WingetService(undefined, jobs => {
    const snapshot = JSON.stringify(jobs);
    const next = writes.catch(() => {}).then(() => writeAtomic(file, snapshot));
    writes = next;
    return next;
  }, history);
  return instance;
}

/** Called before application teardown. Closing a plugin window never stops jobs. */
export function allowQuitWithWinget(): boolean {
  if (!instance?.hasWork()) return true;
  const answer = dialog.showMessageBoxSync({
    type: "question", title: "软件任务仍在进行",
    message: "WinGet 仍有正在执行或排队的任务",
    detail: "继续后台运行可保留任务进度。退出应用将停止管理队列；已启动的安装程序可能继续运行，重新打开后请刷新软件列表确认状态。",
    buttons: ["继续后台运行", "退出应用"], defaultId: 0, cancelId: 0,
  });
  if (answer !== 1) return false;
  instance.stop();
  return true;
}
