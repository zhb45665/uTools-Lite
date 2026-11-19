for (const keyword of ["软件", "软件管理", "winget", "安装软件", "软件更新"]) {
  main.onInput(keyword, (_key, cb) => cb([{
    text: "软件管理", description: "搜索软件 · 查看更新 · 管理后台安装任务", icon: "📦",
    data: { tab: keyword === "软件更新" ? "upgrades" : "installed" },
  }]));
  main.onInputSearch(keyword, (_key, value, cb) => cb([{
    text: `搜索软件：${value}`, description: "在 WinGet 软件源中查询，回车打开软件管理", icon: "📦",
    data: { tab: "search", query: value },
  }]));
}
