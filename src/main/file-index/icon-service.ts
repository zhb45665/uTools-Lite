import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

// Windows Shell resolves shortcuts, custom directories and shell:AppsFolder.
const CSHARP_SOURCE = "using System;\nusing System.IO;\nusing System.Runtime.InteropServices;\nusing System.Drawing;\nusing System.Drawing.Imaging;\n\npublic static class IconSvc\n{\n    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]\n    struct SHFILEINFO\n    {\n        public IntPtr hIcon;\n        public int iIcon;\n        public uint dwAttributes;\n        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szDisplayName;\n        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string szTypeName;\n    }\n\n    [DllImport(\"shell32.dll\", CharSet = CharSet.Unicode)]\n    static extern IntPtr SHGetFileInfo(string path, uint dwFileAttributes, ref SHFILEINFO psfi, uint cbSize, uint uFlags);\n\n    [DllImport(\"user32.dll\")]\n    static extern bool DestroyIcon(IntPtr hIcon);\n\n    [DllImport(\"shell32.dll\", CharSet = CharSet.Unicode)]\n    static extern int SHParseDisplayName(string pszName, IntPtr pbc, out IntPtr ppidl, uint sfgaoIn, out uint psfgaoOut);\n\n    [DllImport(\"shell32.dll\", CharSet = CharSet.Unicode)]\n    static extern IntPtr SHGetFileInfo(IntPtr pidl, uint dwFileAttributes, ref SHFILEINFO psfi, uint cbSize, uint uFlags);\n\n    [DllImport(\"ole32.dll\")]\n    static extern void CoTaskMemFree(IntPtr pv);\n\n    const uint SHGFI_PIDL = 0x000000008;\n    const uint SHGFI_ICON = 0x000000100;\n    const uint SHGFI_LARGEICON = 0x000000000;\n    const uint SHGFI_USEFILEATTRIBUTES = 0x000000010;\n\n    static byte[] Extract(string path)\n    {\n        // Store / builtin (UWP) apps have no file path: their launch target is\n        // shell:AppsFolder\\<AppID>, so resolve it to a PIDL first.\n        if (path.StartsWith(\"shell:\", StringComparison.OrdinalIgnoreCase))\n            return ExtractFromShellPath(path);\n        if (!System.IO.File.Exists(path) && !System.IO.Directory.Exists(path))\n            return null;\n        SHFILEINFO shfi = new SHFILEINFO();\n        uint size = (uint)Marshal.SizeOf(typeof(SHFILEINFO));\n        SHGetFileInfo(path, 0, ref shfi, size, SHGFI_ICON | SHGFI_LARGEICON);\n        IntPtr hIcon = shfi.hIcon;\n        if (hIcon == IntPtr.Zero)\n        {\n            SHGetFileInfo(path, 0x20, ref shfi, size, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);\n            hIcon = shfi.hIcon;\n        }\n        if (hIcon == IntPtr.Zero) return null;\n        try { return RenderPng(hIcon); }\n        finally { DestroyIcon(hIcon); }\n    }\n\n    static byte[] RenderPng(IntPtr hIcon)\n    {\n        using (var ico = Icon.FromHandle(hIcon))\n        using (var full = ico.ToBitmap())\n        using (var bmp32 = new Bitmap(full, 32, 32))\n        using (var ms = new MemoryStream())\n        {\n            bmp32.Save(ms, ImageFormat.Png);\n            return ms.ToArray();\n        }\n    }\n\n    // shell:AppsFolder\\<AppID> -> PIDL -> shell icon (what Explorer shows).\n    static byte[] ExtractFromShellPath(string shellPath)\n    {\n        IntPtr pidl;\n        uint attrs;\n        int hr = SHParseDisplayName(shellPath, IntPtr.Zero, out pidl, 0, out attrs);\n        if (hr != 0 || pidl == IntPtr.Zero) return null;\n        try\n        {\n            SHFILEINFO shfi = new SHFILEINFO();\n            uint size = (uint)Marshal.SizeOf(typeof(SHFILEINFO));\n            IntPtr r = SHGetFileInfo(pidl, 0, ref shfi, size, SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON);\n            if (r == IntPtr.Zero || shfi.hIcon == IntPtr.Zero) return null;\n            try { return RenderPng(shfi.hIcon); }\n            finally { DestroyIcon(shfi.hIcon); }\n        }\n        finally { CoTaskMemFree(pidl); }\n    }\n\n    public static void Main()\n    {\n        Console.InputEncoding = System.Text.Encoding.UTF8;\n        Console.OutputEncoding = System.Text.Encoding.UTF8;\n        string line;\n        while ((line = Console.ReadLine()) != null)\n        {\n            byte[] data = null;\n            try { if (!string.IsNullOrWhiteSpace(line)) data = Extract(line); }\n            catch { }\n            Console.WriteLine(data == null ? \"NULL\" : Convert.ToBase64String(data));\n        }\n    }\n}\n";
const cache = new Map<string, string>();
interface Request { path: string; resolve: (value: string | null) => void; }
const pending = new Map<string, Promise<string | null>>();
const queue: Request[] = [];
let child: ChildProcessWithoutNullStreams | null = null;
let active: Request | null = null;
let timer: NodeJS.Timeout | null = null;
let helperDir: string | null = null;
let stopped = false;
let failures = 0;
function finish(value: string | null): void {
  if (timer) clearTimeout(timer);
  timer = null;
  const request = active;
  active = null;
  if (!request) return;
  if (value) {
    if (cache.size >= 3000) cache.delete(cache.keys().next().value!);
    cache.set(request.path, value);
  }
  pending.delete(request.path);
  request.resolve(value);
}
function serviceFailed(proc: ChildProcessWithoutNullStreams): void {
  if (child !== proc) return;
  child = null;
  proc.kill();
  finish(null);
  failures++;
  pump();
}
function launch(): void {
  if (child || stopped || failures >= 3) return;
  try {
    if (!helperDir) {
      helperDir = mkdtempSync(path.join(tmpdir(), "utools-icons-"));
      writeFileSync(path.join(helperDir, "icons.cs"), CSHARP_SOURCE, "utf8");
    }
    const cs = path.join(helperDir, "icons.cs").replace(/'/g, "''");
    const proc = spawn("powershell.exe", [
      "-NoProfile", "-NoLogo", "-NonInteractive", "-STA",
      "-ExecutionPolicy", "Bypass", "-Command",
      `Add-Type -Path '${cs}' -ReferencedAssemblies 'System.Drawing'; [IconSvc]::Main()`,
    ], { windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
    child = proc;
    const reader = createInterface({ input: proc.stdout });
    reader.on("line", (line) => {
      if (child !== proc || !active) return;
      const png = line.trim();
      finish(png.startsWith("iVBORw0KGgo") ? "data:image/png;base64," + png : null);
      pump();
    });
    proc.stderr.resume();
    proc.stdin.on("error", () => serviceFailed(proc));
    proc.on("error", () => serviceFailed(proc));
    proc.on("close", () => { reader.close(); serviceFailed(proc); });
  } catch { failures = 3; }
}
function pump(): void {
  if (active) return;
  if (stopped || failures >= 3) {
    for (const request of queue.splice(0)) {
      pending.delete(request.path);
      request.resolve(null);
    }
    return;
  }
  if (!queue.length) return;
  launch();
  const proc = child;
  if (!proc) { failures = 3; pump(); return; }
  active = queue.shift()!;
  // Restart a stuck helper so late replies cannot be assigned to another path.
  timer = setTimeout(() => serviceFailed(proc), 8000);
  proc.stdin.write(active.path + "\n");
}
/** Cache successful icons per path, including custom folders. Retry misses. */
export function getIconUrl(p: string): Promise<string | null> {
  if (stopped || process.platform !== "win32" || !p || /[\r\n\0]/.test(p))
    return Promise.resolve(null);
  const hit = cache.get(p);
  if (hit) return Promise.resolve(hit);
  const existing = pending.get(p);
  if (existing) return existing;
  let resolve!: Request["resolve"];
  const promise = new Promise<string | null>((done) => { resolve = done; });
  pending.set(p, promise);
  queue.push({ path: p, resolve });
  pump();
  return promise;
}
export function warmupIcons(): void {
  if (process.platform === "win32") launch();
}
/** Only one speculative request at a time, keeping searches responsive. */
export function preloadIcons(paths: string[]): void {
  void (async () => {
    for (const p of paths) {
      if (stopped || failures >= 3) return;
      await getIconUrl(p);
    }
  })();
}
export function killIcons(): void {
  stopped = true;
  const proc = child;
  child = null;
  proc?.kill();
  finish(null);
  pump();
  cache.clear();
  if (helperDir) {
    // Only remove the directory allocated exclusively by mkdtempSync above.
    try { rmSync(helperDir, { recursive: true, force: true }); } catch { /* in use */ }
    helperDir = null;
  }
}
