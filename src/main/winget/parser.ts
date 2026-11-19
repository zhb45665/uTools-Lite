export interface WingetPackage {
  id: string;
  name: string;
  version: string;
  available: string;
  source: "winget";
  actionable: boolean;
}

export function cleanOutput(value: string): string {
  return value.replace(/\x1b\][^\x07]*(?:\x07|\x1b\\)/g, "")
    .replace(/\x1b\[[0-?]*[ -/]*[@-~]/g, "")
    .replace(/\r\n/g, "\n").replace(/\r/g, "\n")
    .replace(/[\x00-\x08\x0b\x0c\x0e-\x1f]/g, "");
}

// WinGet aligns its tables by terminal cells, not UTF-16 string offsets.
function width(char: string): number {
  if (/\p{Mark}/u.test(char)) return 0;
  const n = char.codePointAt(0)!;
  return n >= 0x1100 && (n <= 0x115f || n === 0x2329 || n === 0x232a ||
    (n >= 0x2e80 && n <= 0xa4cf && n !== 0x303f) ||
    (n >= 0xac00 && n <= 0xd7a3) || (n >= 0xf900 && n <= 0xfaff) ||
    (n >= 0xfe10 && n <= 0xfe19) || (n >= 0xfe30 && n <= 0xfe6f) ||
    (n >= 0xff00 && n <= 0xff60) || (n >= 0xffe0 && n <= 0xffe6) ||
    (n >= 0x1f300 && n <= 0x1faff) || n >= 0x20000) ? 2 : 1;
}
export const displayWidth = (text: string): number => [...text].reduce((n, c) => n + width(c), 0);
function sliceCells(text: string, start: number, end = Infinity): string {
  let position = 0, out = "";
  for (const char of text) {
    const size = width(char);
    if (position >= start && position < end) out += char;
    position += size;
  }
  return out.trim();
}

export function parsePackages(output: string): { packages: WingetPackage[]; tableFound: boolean } {
  const lines = cleanOutput(output).split("\n");
  const packages: WingetPackage[] = [];
  let tableFound = false;
  for (let i = 1; i < lines.length; i++) {
    if (!/^\s*-{5,}\s*$/.test(lines[i])) continue;
    const header = lines[i - 1];
    const columns = [...header.matchAll(/\S+/g)].map(m => ({
      name: m[0].toLowerCase(), start: displayWidth(header.slice(0, m.index)),
    }));
    const idColumn = columns.findIndex(c => c.name === "id");
    const versionColumn = columns.findIndex(c => c.name === "version" || c.name === "版本");
    const availableColumn = columns.findIndex(c => ["available", "可用"].includes(c.name));
    if (idColumn < 1 || versionColumn < 0) continue;
    tableFound = true;
    const cell = (line: string, index: number) => index < 0 ? "" :
      sliceCells(line, columns[index].start, columns[index + 1]?.start);
    for (let j = i + 1; j < lines.length; j++) {
      const line = lines[j];
      const id = cell(line, idColumn), version = cell(line, versionColumn);
      if (!id || !version) continue;
      packages.push({ id, name: cell(line, 0), version,
        available: cell(line, availableColumn), source: "winget",
        // Never execute a truncated or unrecognised package identity.
        actionable: /^[A-Za-z0-9][A-Za-z0-9._+-]{0,199}$/.test(id) && !id.includes("..."),
      });
    }
    break;
  }
  return { packages, tableFound };
}
