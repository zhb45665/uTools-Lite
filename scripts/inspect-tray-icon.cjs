/**
 * Inspect build/tray-icon.png and build/icon.png without image libraries:
 * - dimensions / bit depth / color type from IHDR
 * - downsampled ASCII rendering (so the glyph is visible in a terminal)
 * - corner transparency + dominant background color sanity check
 *
 * Run: node scripts/inspect-tray-icon.cjs
 */
const fs = require("fs");
const path = require("path");
const zlib = require("zlib");

function readPng(file) {
  const buf = fs.readFileSync(file);
  const sig = buf.subarray(0, 8);
  const ok =
    sig[0] === 0x89 && sig[1] === 0x50 && sig[2] === 0x4e && sig[3] === 0x47;
  if (!ok) throw new Error("not a PNG");
  let off = 8;
  let width = 0,
    height = 0,
    depth = 0,
    color = 0;
  const idat = [];
  while (off < buf.length) {
    const len = buf.readUInt32BE(off);
    const type = buf.toString("ascii", off + 4, off + 8);
    const data = buf.subarray(off + 8, off + 8 + len);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      depth = data[8];
      color = data[9];
    } else if (type === "IDAT") {
      idat.push(Buffer.from(data));
    } else if (type === "IEND") {
      break;
    }
    off += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(idat));
  if (color !== 6 || depth !== 8)
    throw new Error(`unsupported color type ${color} / depth ${depth}`);
  // unfilter
  const stride = width * 4;
  const px = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    const f = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= 4 ? px[y * stride + x - 4] : 0;
      const b = y > 0 ? px[(y - 1) * stride + x] : 0;
      const c =
        y > 0 && x >= 4 ? px[(y - 1) * stride + x - 4] : 0;
      const d = y > 0 && x < stride ? px[(y - 1) * stride + x] : 0; // x < stride always true; PAETH below
      let val = line[x];
      if (f === 1) val = (val + a) & 255;
      else if (f === 2) val = (val + b) & 255;
      else if (f === 3) val = (val + ((a + b) >> 1)) & 255;
      else if (f === 4) {
        const p = a + b - c;
        const pa = Math.abs(p - a),
          pb = Math.abs(p - b),
          pc = Math.abs(p - c);
        const pr = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
        val = (val + pr) & 255;
        void d;
      }
      px[y * stride + x] = val;
    }
  }
  return { width, height, depth, color, px, file };
}

function asciiArt(img, cols) {
  const scale = Math.max(1, Math.round(img.width / cols));
  const rows = Math.ceil(img.height / scale);
  const out = [];
  for (let y = 0; y < rows; y++) {
    let line = "";
    for (let x = 0; x < Math.min(cols, Math.ceil(img.width / scale)); x++) {
      // average the block
      let r = 0,
        g = 0,
        b = 0,
        a = 0,
        n = 0;
      for (let dy = 0; dy < scale; dy++) {
        for (let dx = 0; dx < scale; dx++) {
          const xx = x * scale + dx,
            yy = y * scale + dy;
          if (xx >= img.width || yy >= img.height) continue;
          const o = (yy * img.width + xx) * 4;
          r += img.px[o];
          g += img.px[o + 1];
          b += img.px[o + 2];
          a += img.px[o + 3];
          n++;
        }
      }
      if (!n) {
        line += " ";
        continue;
      }
      r /= n;
      g /= n;
      b /= n;
      a /= n;
      if (a < 64) line += " "; // transparent
      else {
        const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        line += lum > 200 ? "#" : lum > 120 ? "+" : lum > 60 ? "." : ":";
      }
    }
    out.push(line);
  }
  return out.join("\n");
}

function cornerAlpha(img) {
  const corners = [
    [0, 0],
    [img.width - 1, 0],
    [0, img.height - 1],
    [img.width - 1, img.height - 1],
  ];
  return corners.map(([x, y]) => img.px[(y * img.width + x) * 4 + 3]);
}

function dominantBg(img) {
  // sample the 4 edge midpoints (should be the rounded-square background)
  const pts = [
    [Math.floor(img.width / 2), 2],
    [2, Math.floor(img.height / 2)],
  ];
  return pts.map(([x, y]) => {
    const o = (y * img.width + x) * 4;
    return `#${[img.px[o], img.px[o + 1], img.px[o + 2]]
      .map((v) => v.toString(16).padStart(2, "0"))
      .join("")}`;
  });
}

const dir = path.join(__dirname, "..", "build");
for (const name of ["tray-icon.png", "icon.png", "logo-ai-v1.png"]) {
  const file = path.join(dir, name);
  if (!fs.existsSync(file)) {
    console.log(`\n=== ${name}: MISSING ===`);
    continue;
  }
  const img = readPng(file);
  console.log(`\n=== ${name} ===`);
  console.log(
    `size: ${img.width}x${img.height}, depth: ${img.depth}, colorType: ${img.color} (6=RGBA)`,
  );
  console.log(`file bytes: ${fs.statSync(file).size}`);
  console.log(`corner alpha: ${cornerAlpha(img).join(", ")}`);
  console.log(`bg samples (edge midpoints): ${dominantBg(img).join(", ")}`);
  if (img.width <= 48) {
    console.log("ascii render (full res):");
    console.log(asciiArt(img, img.width));
  } else {
    console.log("ascii render (scaled to 48 cols):");
    console.log(asciiArt(img, 48));
  }
}
