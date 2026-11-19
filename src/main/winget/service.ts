import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { StringDecoder } from "node:string_decoder";
import { cleanOutput, parsePackages, WingetPackage } from "./parser";

export type Action = "install" | "upgrade" | "uninstall";
export type QueryKind = "search" | "installed" | "upgrades";
export interface PackageRow extends WingetPackage { token: string; actions: Action[]; }
export interface Job {
  id: string; action: Action; package: WingetPackage;
  state: "queued" | "running" | "succeeded" | "failed" | "canceled" | "interrupted";
  createdAt: number; finishedAt?: number; output: string; exitCode?: number;
  acceptSource: boolean; acceptPackage: boolean;
}
export interface RunResult { code: number; output: string; }
export type Runner = (args: string[], timeoutMs: number, onData?: (text: string) => void) => Promise<RunResult>;

/** No shell interpretation, no arbitrary executable or installer overrides. */
export const runWinget: Runner = (args, timeoutMs, onData) => new Promise((resolve, reject) => {
  const proc = spawn("winget.exe", args, { windowsHide: true, shell: false, stdio: ["ignore", "pipe", "pipe"] });
  const stdout = new StringDecoder("utf8"), stderr = new StringDecoder("utf8");
  let output = "", bytes = 0, done = false;
  const timer = timeoutMs ? setTimeout(() => {
    proc.kill(); finish(new Error("WinGet 查询超时，请检查网络和软件源后重试。"));
  }, timeoutMs) : null;
  function finish(error?: Error, code = -1) {
    if (done) return;
    done = true;
    if (timer) clearTimeout(timer);
    if (error) reject(error); else resolve({ code, output: cleanOutput(output) });
  }
  function append(text: string) {
    if (done) return;
    bytes += Buffer.byteLength(text);
    // Queries require the full table; mutation jobs only keep a bounded log tail.
    if (!onData && bytes > 4 * 1024 * 1024) {
      proc.kill(); finish(new Error("WinGet 输出过大，请缩小查询范围。")); return;
    }
    output = onData ? (output + text).slice(-64000) : output + text;
    onData?.(cleanOutput(text));
  }
  proc.stdout.on("data", data => append(stdout.write(data)));
  proc.stderr.on("data", data => append(stderr.write(data)));
  proc.on("error", error => finish(new Error(`无法运行 WinGet：${error.message}。请安装或修复“应用安装程序”。`)));
  proc.on("close", code => { append(stdout.end()); append(stderr.end()); finish(undefined, code ?? -1); });
});

const codeText = (code: number) => `0x${(code >>> 0).toString(16).toUpperCase().padStart(8, "0")}`;
const noMatches = (code: number) => (code >>> 0) === 0x8a150014;
function checkResult(result: RunResult): void {
  if (result.code !== 0 && !noMatches(result.code))
    throw new Error(`WinGet 返回 ${codeText(result.code)}\n${result.output.slice(-12000)}`);
}

export class WingetService {
  private jobs: Job[];
  private records = new Map<string, PackageRow>();
  private cache = new Map<string, { at: number; value: { rows: PackageRow[]; output: string; updatedAt: number } }>();
  private queries = new Map<string, Promise<{ rows: PackageRow[]; output: string; updatedAt: number }>>();
  private busy = false;
  private version = "";
  private stopped = false;
  private ready = new Set<string>();
  constructor(private run: Runner = runWinget, private persist: (jobs: Job[]) => Promise<void> = async () => {}, history: Job[] = []) {
    this.jobs = history.slice(-100).map(job => ({ ...job,
      state: job.state === "running" || job.state === "queued" ? "interrupted" : job.state,
      output: (job.output || "").slice(-64000),
    }));
  }
  async status() {
    if (!this.version) {
      const result = await this.run(["--version"], 10000);
      if (result.code !== 0 || !/^v?\d+\.\d+/m.test(result.output)) throw new Error("未检测到可用的 WinGet。请安装或修复“应用安装程序”。");
      this.version = result.output.trim();
      const match = /v?(\d+)\.(\d+)/.exec(this.version)!;
      if (+match[1] < 1 || (+match[1] === 1 && +match[2] < 6)) {
        this.version = ""; throw new Error("需要 WinGet 1.6 或以上版本，请更新“应用安装程序”。");
      }
    }
    return { version: this.version, source: "winget" };
  }
  async query(kind: QueryKind, rawQuery = "", acceptSource = false, refresh = false) {
    if (!["search", "installed", "upgrades"].includes(kind)) throw new Error("不支持的查询类型");
    const query = String(rawQuery).trim();
    if (query.length > 160 || /[\x00-\x1f]/.test(query) || query.startsWith("-")) throw new Error("查询内容无效");
    if (kind === "search" && query.length < 2) throw new Error("请输入至少 2 个字符搜索软件");
    const key = JSON.stringify([kind, query, acceptSource]);
    const cached = this.cache.get(key);
    if (!refresh && cached && Date.now() - cached.at < 60000) return cached.value;
    const pending = this.queries.get(key);
    if (pending) return pending;
    if (this.queries.size >= 2) throw new Error("查询正在进行，请稍后重试");
    const work = (async () => {
      await this.status();
      const args = kind === "search" ? ["search", "--query", query, "--count", "100"] :
        ["list", ...(kind === "upgrades" ? ["--upgrade-available"] : []), ...(query ? ["--query", query] : [])];
      args.push("--source", "winget", "--disable-interactivity");
      if (acceptSource) args.push("--accept-source-agreements");
      const result = await this.run(args, 90000);
      checkResult(result);
      const parsed = parsePackages(result.output);
      if (!parsed.tableFound && !noMatches(result.code)) throw new Error(`无法识别 WinGet 列表，未执行任何软件操作。\n${result.output.slice(-12000)}`);
      const rows = parsed.packages.map(pkg => {
        const row: PackageRow = { ...pkg, token: randomUUID(), actions: !pkg.actionable ? [] :
          kind === "search" ? ["install"] : pkg.available ? ["upgrade", "uninstall"] : ["uninstall"] };
        this.records.set(row.token, row);
        return row;
      });
      // Bound stale selection tokens; expired selections require a refresh.
      while (this.records.size > 10000) this.records.delete(this.records.keys().next().value!);
      const value = { rows, output: result.output, updatedAt: Date.now() };
      if (this.cache.size >= 20) this.cache.delete(this.cache.keys().next().value!);
      this.cache.set(key, { at: Date.now(), value });
      return value;
    })();
    this.queries.set(key, work);
    try { return await work; } finally { this.queries.delete(key); }
  }
  selection(token: string, action?: Action): PackageRow {
    const row = this.records.get(token);
    if (!row || !row.actionable || (action && !row.actions.includes(action))) throw new Error("软件条目已失效或不支持此操作，请刷新列表");
    return { ...row, actions: [...row.actions] };
  }
  async details(token: string, acceptSource: boolean) {
    const row = this.selection(token);
    const result = await this.run(["show", "--id", row.id, "--exact", "--source", "winget", "--disable-interactivity",
      ...(acceptSource ? ["--accept-source-agreements"] : [])], 90000);
    checkResult(result);
    return { output: result.output };
  }
  async enqueue(token: string, action: Action, acceptSource: boolean, acceptPackage: boolean) {
    const row = this.selection(token, action);
    if (this.stopped) throw new Error("应用正在退出");
    if (action !== "uninstall" && !acceptPackage) throw new Error("请先确认接受该软件的许可协议");
    if (this.jobs.some(j => j.package.id === row.id && ["queued", "running"].includes(j.state))) throw new Error("该软件已有待执行任务");
    if (this.jobs.filter(j => ["queued", "running"].includes(j.state)).length >= 20) throw new Error("任务队列已满，请等待当前任务完成");
    const { token: _token, actions: _actions, ...pkg } = row;
    const job: Job = { id: randomUUID(), action, package: pkg, state: "queued", createdAt: Date.now(), output: "", acceptSource, acceptPackage };
    this.jobs.push(job);
    if (this.jobs.length > 100) {
      const oldest = this.jobs.findIndex(j => !["queued", "running"].includes(j.state));
      if (oldest >= 0) this.jobs.splice(oldest, 1);
    }
    try { await this.persist(this.snapshot()); } catch (error) { this.jobs = this.jobs.filter(j => j !== job); throw error; }
    this.ready.add(job.id);
    void this.pump();
    return { id: job.id };
  }
  snapshot(): Job[] { return this.jobs.map(j => ({ ...j, package: { ...j.package } })); }
  hasWork(): boolean { return this.jobs.some(j => ["queued", "running"].includes(j.state)); }
  async cancel(id: string) {
    const job = this.jobs.find(j => j.id === id);
    if (!job || job.state !== "queued") throw new Error("只能取消尚未开始的任务");
    job.state = "canceled"; job.finishedAt = Date.now();
    this.ready.delete(job.id);
    await this.persist(this.snapshot());
    return { ok: true };
  }
  stop(): void { this.stopped = true; }
  private async pump() {
    if (this.busy || this.stopped) return;
    const job = this.jobs.find(j => j.state === "queued" && this.ready.has(j.id));
    if (!job) return;
    this.busy = true; job.state = "running";
    this.ready.delete(job.id);
    try {
      await this.persist(this.snapshot());
      const args = [job.action, "--id", job.package.id, "--exact", "--source", "winget", "--disable-interactivity"];
      // .NET shares a WinGet ID across architectures. Preserve the selected
      // installed entry instead of letting WinGet choose the machine default.
      if (job.action !== "install" && /^Microsoft\.DotNet\./i.test(job.package.id)) {
        const architecture = /\((x86|x64|arm64)\)\s*$/i.exec(job.package.name)?.[1].toLowerCase();
        if (!architecture || /…|\.\.\./.test(job.package.name)) {
          throw new Error("无法准确识别此 .NET 条目的架构，请在终端明确指定架构后操作。");
        }
        if (job.action === "upgrade") args.push("--architecture", architecture);
        else throw new Error("此 .NET 包包含多个架构，请通过 Windows 设置中的完整名称卸载对应版本。");
      }
      if (job.acceptSource) args.push("--accept-source-agreements");
      if (job.action !== "uninstall" && job.acceptPackage) args.push("--accept-package-agreements");
      // Keep installer UI/UAC available. Never force, reboot, or kill an installer on a timer.
      const result = await this.run(args, 0, text => { job.output = (job.output + text).slice(-64000); });
      job.exitCode = result.code;
      job.output = result.output;
      job.state = result.code === 0 ? "succeeded" : "failed";
      if (result.code !== 0) {
        const hint = (result.code >>> 0) === 0x8a15008e
          ? "新旧版本安装方式不同，需要核对现有安装并重新安装，直接重试更新无法解决。"
          : /\b1603\b/.test(result.output)
            ? "安装器报告 1603，请查看上方路径中的详细安装日志；此代码本身不能确定原因。"
            : "请检查上述日志；必要时在终端处理安装器交互。";
        job.output += `\n退出码：${codeText(result.code)}。${hint}`;
      }
    } catch (error) { job.state = "failed"; job.output += `\n${String(error)}`; }
    finally {
      job.finishedAt = Date.now(); this.cache.clear();
      try { await this.persist(this.snapshot()); } catch (error) { job.output += `\n任务记录保存失败：${String(error)}`; }
      this.busy = false; void this.pump();
    }
  }
}
