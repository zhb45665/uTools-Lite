import { BrowserWindow } from "electron";
import { TodoService } from "./service";
export const todos = new TodoService(undefined, undefined, () => {
  for (const win of BrowserWindow.getAllWindows()) if (!win.isDestroyed()) win.webContents.send("todo:changed");
});
