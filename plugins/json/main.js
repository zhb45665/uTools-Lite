for (const keyword of ["json", "JSON处理", "JSON格式化", "格式化"]) {
  main.onInput(keyword, (_keyword, cb) => cb([{ text: "JSON 处理", description: "格式化 · 压缩 · 校验 · 字符串转义", data: { action: "open" } }]));
  main.onInputSearch(keyword, (_keyword, value, cb) => cb([{ text: "在 JSON 工作台中打开", description: "带入文本并校验", data: { value } }]));
}
