/* Strict JSON parser. Tokens retain numeric lexemes, key order and duplicate keys. */
(function (root) {
  const MAX_LENGTH = 2 * 1024 * 1024;
  function process(text, action = "format", indent = 2) {
    text = String(text);
    let pos = 0, duplicates = 0;
    const tokens = [];
    function fail(message, at = pos) {
      const lines = text.slice(0, at).split(/\r\n|\r|\n/);
      const error = new Error(message);
      Object.assign(error, { position: at, line: lines.length, column: lines[lines.length - 1].length + 1 });
      throw error;
    }
    if (text.length > MAX_LENGTH) fail("文本超过 2 Mi 字符限制", 0);
    if (action === "escape") return { output: JSON.stringify(text), duplicates: 0 };
    function skip() { while (pos < text.length && /[\x20\t\r\n]/.test(text[pos])) pos++; }
    function token(start) {
      if (tokens.length >= 500000) fail("JSON 元素过多");
      tokens.push(text.slice(start, pos));
    }
    function string() {
      const start = pos++;
      while (pos < text.length) {
        const ch = text[pos++];
        if (ch === '"') { token(start); return JSON.parse(text.slice(start, pos)); }
        if (ch.charCodeAt(0) < 32) fail("字符串内不能包含未转义的控制字符", pos - 1);
        if (ch === "\\") {
          const escape = text[pos++];
          if (escape === "u") {
            if (!/^[0-9a-fA-F]{4}$/.test(text.slice(pos, pos + 4))) fail("Unicode 转义需要四位十六进制数字");
            pos += 4;
          } else if (!escape || !'"\\/bfnrt'.includes(escape)) fail("无效的字符串转义", pos - 1);
        }
      }
      fail("字符串缺少结束引号", text.length);
    }
    function symbol(ch) {
      skip();
      if (text[pos] !== ch) fail(`此处需要 ${ch}`);
      const start = pos++;
      token(start);
    }
    function value(depth) {
      skip();
      if (depth > 128) fail("嵌套超过 128 层限制");
      const ch = text[pos];
      if (ch === '"') { string(); return; }
      if (ch === "{" || ch === "[") {
        const object = ch === "{", end = object ? "}" : "]", keys = new Set();
        symbol(ch); skip();
        if (text[pos] === end) { symbol(end); return; }
        while (true) {
          if (object) {
            skip();
            if (text[pos] !== '"') fail("对象键必须使用双引号");
            const key = string();
            if (keys.has(key)) duplicates++;
            keys.add(key);
            symbol(":");
          }
          value(depth + 1); skip();
          if (text[pos] === end) { symbol(end); return; }
          symbol(",");
        }
      }
      const match = /^(?:-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)/.exec(text.slice(pos));
      if (!match) fail("需要 JSON 值（对象、数组、字符串、数字、true、false 或 null）");
      const start = pos;
      pos += match[0].length;
      token(start);
    }
    value(0); skip();
    if (pos !== text.length) fail("JSON 值后存在多余内容");
    if (action === "validate") return { output: null, duplicates };
    if (action === "unescape") {
      if (tokens.length !== 1 || tokens[0][0] !== '"') fail("反转义需要一个带双引号的 JSON 字符串", 0);
      return { output: JSON.parse(tokens[0]), duplicates };
    }
    if (action === "compress") return { output: tokens.join(""), duplicates };
    if (action !== "format") fail("未知操作", 0);
    const parts = []; let level = 0, length = 0;
    const unit = " ".repeat(indent === 4 ? 4 : 2);
    function add(part) {
      length += part.length;
      if (length > 8 * 1024 * 1024) fail("格式化结果超过 8 Mi 字符限制", 0);
      parts.push(part);
    }
    tokens.forEach((t, i) => {
      if (t === "{" || t === "[") {
        add(t); level++;
        if (tokens[i + 1] !== "}" && tokens[i + 1] !== "]") add("\n" + unit.repeat(level));
      } else if (t === "}" || t === "]") {
        level--;
        if (tokens[i - 1] !== "{" && tokens[i - 1] !== "[") add("\n" + unit.repeat(level));
        add(t);
      } else if (t === ",") add(",\n" + unit.repeat(level));
      else if (t === ":") add(": ");
      else add(t);
    });
    return { output: parts.join(""), duplicates };
  }
  const api = { process, MAX_LENGTH };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.JsonTools = api;
})(globalThis);
