for (const keyword of ["待办", "todo", "待办事项"]) {
  main.onInput(keyword, (_key, cb) => cb([{ text: "待办事项", description: "查看今天、未完成和已完成的事项" }]));
  main.onInputSearch(keyword, (_key, value, cb) => cb([{ text: `添加待办：${value}`, description: "今天 · 按回车创建", data: { create: value } }]));
}
