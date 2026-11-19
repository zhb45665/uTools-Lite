import { todos } from "../todo/host";
import fs from "node:fs";
import path from "node:path";
import { clipboard, shell, dialog } from "electron";
import { suspendBlurHide, resumeBlurHide } from "../launcher-window";
import { Manifest, pluginDataDir } from "./manifest";
import { writeAtomic } from "./atomic-file";
import {
  pickOcrImage,
  readClipboardImage,
  recognizeImage,
} from "../ocr-service";
import {
  deletePluginFile,
  listPluginFiles,
  readPluginFile,
  writePluginFile,
} from "../database";
import { captureScreenRegion } from "../ocr-screen-capture";
import { getWingetService } from "../winget/host";
import type { Action, QueryKind } from "../winget/service";
import {
  assertInside,
  checkFsAccess,
  isInsideAuthorizedDir,
  resolvePluginPath,
} from "./permissions";

/**
 * The host-side capability gate: the ONLY place in the app that serves a
 * plugin's fs / clipboard / net / shell requests.
 *
 * - manifest permission check first (undeclared => rejected)
 * - fs: private data dir is free; authorized dirs pass; anything else
 *   prompts the user via an inline card
 * - net: proxied through Node's global fetch, body returned as text
 */

export interface GateContext {
  /** Ask the user to authorize a directory (inline card). Resolves true on grant. */
  requestDirGrant: (
    pluginId: string,
    pluginName: string,
    dir: string,
    purpose: string,
  ) => Promise<boolean>;
}

const FETCH_TIMEOUT_MS = 15000;
const MAX_BODY = 1024 * 1024;

export class ApiServer {
  private handlers = new Map<
    string,
    (m: Manifest, p: any) => unknown | Promise<unknown>
  >();

  constructor(private ctx: GateContext) {
    for (const method of ["list", "mutate"]) this.handlers.set(`todo.${method}`, (m, p) => {
      if (m.id !== "todo" || !m.builtin) throw new Error("待办能力仅供内置插件使用");
      return method === "list" ? todos.list() : todos.mutate(p);
    });
    const winget = (m: Manifest) => {
      if (m.id !== "winget" || !m.builtin) throw new Error("软件管理能力仅供内置 WinGet 插件使用");
      return getWingetService();
    };
    this.handlers.set("winget.status", m => winget(m).status());
    this.handlers.set("winget.query", (m, p) => winget(m).query(p?.kind as QueryKind, String(p?.query ?? ""), p?.acceptSource === true, p?.refresh === true));
    this.handlers.set("winget.details", (m, p) => winget(m).details(String(p?.token ?? ""), p?.acceptSource === true));
    this.handlers.set("winget.jobs", m => ({ jobs: winget(m).snapshot() }));
    this.handlers.set("winget.cancel", (m, p) => winget(m).cancel(String(p?.id ?? "")));
    this.handlers.set("winget.enqueue", async (m, p) => {
      const service = winget(m);
      const action = p?.action as Action;
      if (!["install", "upgrade", "uninstall"].includes(action)) throw new Error("不支持的软件操作");
      const token = String(p?.token ?? "");
      const row = service.selection(token, action);
      const label = { install: "安装", upgrade: "更新", uninstall: "卸载" }[action];
      suspendBlurHide();
      try {
        const result = await dialog.showMessageBox({
          type: "question", title: `确认${label}软件`,
          message: `${label} ${row.name}？`,
          detail: `软件 ID：${row.id}\n来源：winget\n当前列表版本：${row.version}${row.available ? ` → ${row.available}` : ""}\n\n${action === "uninstall" ? "将运行该软件的卸载程序。" : "安装或更新将使用源中当前可用的版本。可先在软件详情中查看许可信息。"}\nWindows 可能要求管理员授权或显示安装程序。`,
          buttons: ["取消", `确认${label}`], defaultId: 0, cancelId: 0,
          ...(action !== "uninstall" ? { checkboxLabel: "我已查看并接受该软件及其依赖的许可协议", checkboxChecked: false } : {}),
        });
        if (result.response !== 1) return { canceled: true };
        if (action !== "uninstall" && !result.checkboxChecked) throw new Error("未接受软件许可协议，任务未创建");
        return service.enqueue(token, action, p?.acceptSource === true, result.checkboxChecked);
      } finally { resumeBlurHide(); }
    });
    this.handlers.set("fs.read", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "访问");
      if (this.isPrivatePath(m, target)) return { content: readPluginFile(m.id, this.privateRelative(m, target)) };
      return { content: await fs.promises.readFile(target, "utf8") };
    });
    this.handlers.set("fs.write", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "写入");
      if (this.isPrivatePath(m, target)) {
        writePluginFile(m.id, this.privateRelative(m, target), String(p?.content ?? ""));
        return { ok: true };
      }
      await fs.promises.mkdir(path.dirname(target), { recursive: true });
      await fs.promises.writeFile(target, String(p?.content ?? ""), "utf8");
      return { ok: true };
    });
    this.handlers.set("fs.list", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "列出");
      if (this.isPrivatePath(m, target)) return { entries: listPluginFiles(m.id, this.privateRelative(m, target) || ".") };
      return { entries: await this.listEntries(target) };
    });
    this.handlers.set("fs.delete", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "删除");
      if (this.isPrivatePath(m, target)) {
        deletePluginFile(m.id, this.privateRelative(m, target));
        return { ok: true };
      }
      await fs.promises.unlink(target);
      return { ok: true };
    });
    this.handlers.set("fs.delete", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "删除");
      if (this.isPrivatePath(m, target)) {
        deletePluginFile(m.id, this.privateRelative(m, target));
        return { ok: true };
      }
      // Refuse to delete a directory; notes only ever unlinks note files.
      if ((await fs.promises.stat(target)).isDirectory()) {
        throw new Error("refusing to delete a directory");
      }
      await fs.promises.unlink(target);
      return { ok: true };
    });
    this.handlers.set("fs.writeAtomic", async (m, p) => {
      const target = await this.guardFs(m, p?.path, "写入");
      if (this.isPrivatePath(m, target)) {
        writePluginFile(m.id, this.privateRelative(m, target), String(p?.content ?? ""), p?.exclusive === true);
        return { ok: true };
      }
      await writeAtomic(
        target,
        String(p?.content ?? ""),
        p?.exclusive === true,
      );
      return { ok: true };
    });
    this.handlers.set("password.backupSave", async (m, p) => {
      if (m.id !== "password" || !m.permissions.includes("fs"))
        throw new Error("backup capability unavailable");
      const content = String(p?.encrypted ?? "");
      let blob;
      try {
        blob = JSON.parse(content);
      } catch {
        throw new Error("invalid encrypted backup");
      }
      if (
        !blob?.kdf ||
        !blob?.iv ||
        !blob?.tag ||
        typeof blob?.data !== "string"
      )
        throw new Error("invalid encrypted backup");
      suspendBlurHide();
      try {
        const result = await dialog.showSaveDialog({
          title: "保存加密备份",
          defaultPath: `utools-vault-${new Date().toISOString().slice(0, 10)}.json`,
          filters: [{ name: "加密密码本", extensions: ["json"] }],
        });
        if (result.canceled || !result.filePath) return { canceled: true };
        if (
          path
            .resolve(result.filePath)
            .toLowerCase()
            .startsWith(
              path.resolve(pluginDataDir(m.id)).toLowerCase() + path.sep,
            )
        )
          throw new Error("请选择密码本数据目录之外的位置保存备份");
        await writeAtomic(result.filePath, content);
        return { saved: true };
      } finally {
        resumeBlurHide();
      }
    });
    this.handlers.set("password.backupPick", async (m) => {
      if (m.id !== "password" || !m.permissions.includes("fs"))
        throw new Error("backup capability unavailable");
      suspendBlurHide();
      try {
        const result = await dialog.showOpenDialog({
          title: "选择加密备份",
          properties: ["openFile"],
          filters: [{ name: "加密密码本", extensions: ["json"] }],
        });
        if (result.canceled || !result.filePaths[0]) return { canceled: true };
        const file = result.filePaths[0];
        if ((await fs.promises.stat(file)).size > 10 * 1024 * 1024)
          throw new Error("备份文件过大");
        return {
          encrypted: await fs.promises.readFile(file, "utf8"),
          name: path.basename(file),
        };
      } finally {
        resumeBlurHide();
      }
    });
    this.handlers.set("clipboard.read", (m) => this.clipboardRead(m));
    this.handlers.set("clipboard.write", (m, p) => this.clipboardWrite(m, p));
    this.handlers.set("ocr.clipboardImage", (m) => {
      this.assertOcrPlugin(m);
      return readClipboardImage();
    });
    this.handlers.set("ocr.pickImage", (m) => {
      this.assertOcrPlugin(m);
      return pickOcrImage();
    });
    this.handlers.set("ocr.captureScreen", (m) => {
      this.assertOcrPlugin(m);
      return captureScreenRegion();
    });
    this.handlers.set("ocr.recognize", (m, p) => {
      this.assertOcrPlugin(m);
      return recognizeImage(String(p?.dataUrl ?? ""));
    });
    this.handlers.set("net.fetch", (m, p) => this.netFetch(m, p));
    this.handlers.set("shell.openPath", (m, p) => this.shellOpen(m, p));
    this.handlers.set("data.dir", (m) => ({ dir: pluginDataDir(m.id) }));
    this.handlers.set("perm.request", (m, p) => this.permRequest(m, p));
  }

  /**
   * Wire one sandbox's plugin -> host requests to this gate.
   */
  attach(
    sandbox: {
      onMethod: (m: string, h: (p: any) => unknown | Promise<unknown>) => void;
    },
    manifest: Manifest,
  ): void {
    const m = manifest;
    for (const [method, handler] of this.handlers) {
      sandbox.onMethod(method, (p) => handler(m, p));
    }
  }

  /**
   * Invoke a capability directly (used for detail-frame uTools.* calls).
   * Same gate as the sandbox: manifest permissions + dir authorization.
   */
  async invoke(
    manifest: Manifest,
    method: string,
    params: Record<string, unknown>,
  ): Promise<unknown> {
    const handler = this.handlers.get(method);
    if (!handler) throw new Error(`unknown capability "${method}"`);
    return handler(manifest, params ?? {});
  }

  // ----------------------------------------------------------------- fs
  /**
   * Async fs guard: manifest check -> data dir / authorized dir check ->
   * interactive grant prompt. Returns the resolved absolute path, or throws.
   */
  private async guardFs(
    m: Manifest,
    rawPath: unknown,
    opLabel: string,
  ): Promise<string> {
    if (!m.permissions.includes("fs")) {
      throw new Error(`plugin "${m.id}" has no "fs" permission`);
    }
    const abs = resolvePluginPath(m.id, String(rawPath ?? ""));
    const verdict = checkFsAccess(m.id, abs);
    if (verdict.ok) return abs;
    const granted = await this.ctx.requestDirGrant(
      m.id,
      m.name,
      verdict.offerDir,
      `插件需要${opLabel}目录`,
    );
    if (!granted) {
      throw new Error(`user denied access to ${verdict.offerDir}`);
    }
    return assertInside(verdict.offerDir, abs);
  }

  private isPrivatePath(m: Manifest, target: string): boolean {
    const root = pluginDataDir(m.id);
    return target === root || target.startsWith(root + path.sep);
  }

  private privateRelative(m: Manifest, target: string): string {
    return path.relative(pluginDataDir(m.id), target).replace(/\\/g, "/");
  }

  private async listEntries(
    target: string,
  ): Promise<{ name: string; dir: boolean; size: number }[]> {
    const dirents = await fs.promises.readdir(target, { withFileTypes: true });
    const out: { name: string; dir: boolean; size: number }[] = [];
    for (const e of dirents) {
      let size = 0;
      if (!e.isDirectory()) {
        try {
          size = (await fs.promises.stat(path.join(target, e.name))).size;
        } catch {
          /* ignore */
        }
      }
      out.push({ name: e.name, dir: e.isDirectory(), size });
    }
    out.sort((a, b) =>
      a.dir === b.dir ? a.name.localeCompare(b.name) : a.dir ? -1 : 1,
    );
    return out;
  }

  // ---------------------------------------------------------- clipboard
  private async clipboardRead(m: Manifest): Promise<{ text: string }> {
    if (!m.permissions.includes("clipboard")) {
      throw new Error(`plugin "${m.id}" has no "clipboard" permission`);
    }
    return { text: clipboard.readText() };
  }

  private assertOcrPlugin(m: Manifest): void {
    if (m.id !== "ocr" || !m.permissions.includes("clipboard")) {
      throw new Error("OCR capability unavailable");
    }
  }

  private async clipboardWrite(m: Manifest, p: any): Promise<{ ok: true }> {
    if (!m.permissions.includes("clipboard")) {
      throw new Error(`plugin "${m.id}" has no "clipboard" permission`);
    }
    clipboard.writeText(String(p?.text ?? ""));
    return { ok: true };
  }

  // ----------------------------------------------------------------- net
  private async netFetch(
    m: Manifest,
    p: any,
  ): Promise<{ status: number; body: string }> {
    if (!m.permissions.includes("net")) {
      throw new Error(`plugin "${m.id}" has no "net" permission`);
    }
    const url = String(p?.url ?? "");
    if (!/^https?:\/\//i.test(url)) {
      throw new Error(`only http(s) URLs are allowed, got "${url}"`);
    }
    const opts: any =
      p?.options && typeof p.options === "object" ? p.options : {};
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), FETCH_TIMEOUT_MS);
    try {
      const res = await fetch(url, {
        method: typeof opts.method === "string" ? opts.method : "GET",
        headers: opts.headers,
        body: typeof opts.body === "string" ? opts.body : undefined,
        signal: controller.signal,
      });
      const body = await res.text();
      return { status: res.status, body: body.slice(0, MAX_BODY) };
    } finally {
      clearTimeout(timer);
    }
  }

  // --------------------------------------------------------------- shell
  private async shellOpen(
    m: Manifest,
    p: any,
  ): Promise<{ ok: boolean; error?: string }> {
    const target = resolvePluginPath(m.id, String(p?.path ?? ""));
    const err = await shell.openPath(target);
    if (err) return { ok: false, error: err };
    return { ok: true };
  }

  // --------------------------------------------------------- explicit ask
  private async permRequest(
    m: Manifest,
    p: any,
  ): Promise<{ granted: boolean }> {
    const target = String(p?.target ?? "");
    const kind = p?.kind === "net" ? "net" : "dir";
    if (kind === "dir") {
      const abs = resolvePluginPath(m.id, target);
      if (isInsideAuthorizedDir(m.id, abs) || checkFsAccess(m.id, abs).ok) {
        return { granted: true };
      }
      const dir = path.dirname(abs);
      const granted = await this.ctx.requestDirGrant(
        m.id,
        m.name,
        dir,
        String(p?.purpose ?? "插件申请目录访问"),
      );
      return { granted };
    }
    // net: P2 grants on manifest declaration (domain whitelist is P3).
    return { granted: m.permissions.includes("net") };
  }
}
