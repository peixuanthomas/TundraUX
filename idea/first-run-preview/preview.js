"use strict";

const variant = document.body.dataset.variant;
const variants = {
  quick: ["A", "一页确认", "核对默认值，有需要再展开。", "index.html"],
  guided: ["B", "逐步设置", "每次处理一件事，最后一起确认。", "guided.html"],
  home: ["C", "首页试用", "在首页样例上直接试出喜欢的效果。", "home.html"],
};
const params = new URLSearchParams(location.search);
let platform = ["Windows", "Linux", "macOS"].includes(params.get("platform")) ? params.get("platform") : "Windows";
const defaultLook = () => ({
  theme: "tundra", mode: "full", shape: "rounded",
  icons: platform === "Linux" ? "ascii" : "image", motion: "full",
});
const initial = () => ({lang: "zh-CN", zone: "UTC", ...defaultLook(), shortcuts: apps.map(app => app.image)});
let draft = initial();
const firstSection = {quick: "", guided: "region", home: "shortcuts"}[variant];
let section = firstSection;
let editingReview = false;
let finished = false;
const groups = ["region", "appearance", "interaction"];
const steps = [...groups, "review"];
const assetRoot = "../../crates/ascii-assets/assets/themes/default/";
const root = document.getElementById("preview");
const words = (zh, en) => draft.lang === "zh-CN" ? zh : en;
const localName = item => words(...item.name);
const groupNames = () => ({
  region: words("语言与时间", "Language & time"), appearance: words("主题与边框", "Theme & frame"),
  interaction: words("图标与动效", "Icons & motion"), review: words("确认配置", "Review"),
});
const currentTheme = () => schemes.find(item => item.id === draft.theme);
const zoneName = () => platform === "Linux" ? words("跟随系统", "System time") : localName(timezones.find(item => item.id === draft.zone));
const classicColors = {canvas:"#000000", surface:"#000000", raised:"#161616", text:"#FFFFFF", muted:"#C0C0C0", accent:"#64DD64", border:"#D0D0D0"};
const colors = () => draft.mode === "classic" ? classicColors : currentTheme().colors;
const shapeName = () => draft.shape === "rounded" ? words("圆角", "Rounded") : words("直角", "Square");
const iconName = () => draft.icons === "image" ? words("图片图标", "Images") : words("字符图标", "ASCII icons");
const motionName = () => draft.motion === "full" ? words("完整动效", "Full motion") : words("减少动效", "Reduced motion");
const languageName = () => draft.lang === "zh-CN" ? "简体中文" : "English";
const themeName = () => draft.mode === "classic" ? words("经典色", "Classic") : localName(currentTheme());
const button = (action, label, cls = "") => `<button type="button" data-action="${action}" class="${cls}">${label}</button>`;
const key = label => `<kbd>${label}</kbd>`;
const esc = text => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

// Project stacked ridgelines into Braille cells so the welcome illustration can also fit a terminal.
function terrain() {
  const w = 118, h = 48;
  const dots = Array.from({length: h}, () => new Uint8Array(w));
  const horizon = new Array(w).fill(h);
  const peak = (x, z, cx, cz, sx, sz, height) =>
    height * Math.max(0, 1 - Math.abs(x - cx) / sx - Math.abs(z - cz) / sz);
  for (let z = 0; z <= 27; z++) {
    let lastY = null;
    for (let x = 0; x < w; x++) {
      if (x < 14 - z / 2 || x > 116 - z / 2) continue;
      const height = Math.max(
        peak(x, z, 46, 17, 38, 16, 27),
        peak(x, z, 69, 14, 41, 19, 37),
        peak(x, z, 89, 11, 28, 17, 23)
      );
      const y = Math.round(25 + (27 - z) * 0.71 - height + Math.cos(x / 8 + z / 6) * 1.3);
      if (y < horizon[x]) {
        for (let i = Math.min(lastY ?? y, y); i <= Math.min(Math.max(lastY ?? y, y), horizon[x] - 1); i++) {
          if (i >= 0 && i < h) dots[i][x] = 1;
        }
        horizon[x] = y;
      }
      lastY = y;
    }
  }
  const bits = [[1, 8], [2, 16], [4, 32], [64, 128]];
  const lines = [];
  for (let y = 0; y < h; y += 4) {
    let line = "";
    for (let x = 0; x < w; x += 2) {
      let cell = 0;
      for (let j = 0; j < 4; j++) for (let i = 0; i < 2; i++) cell |= dots[y+j][x+i] * bits[j][i];
      line += String.fromCharCode(0x2800 + cell);
    }
    lines.push(line);
  }
  return lines.join("\n");
}
const mountain = terrain();

function field(title, content) {
  return `<div class="field"><span class="field-label">${title}</span>${content}</div>`;
}
function choices(name, label, options) {
  return `<div class="choices" role="group" aria-label="${label}">${options.map(([value, text]) =>
    `<button type="button" data-field="${name}" data-value="${value}" aria-pressed="${draft[name] === value}">${text}</button>`
  ).join("")}</div>`;
}
function dropdown(name, title, options, disabled = false) {
  return `<label class="field"><span class="field-label">${title}</span>
    <select data-field="${name}" ${disabled ? "disabled" : ""}>${options.map(item =>
      `<option value="${item.id}" ${item.id === draft[name] ? "selected" : ""}>${localName(item)}</option>`).join("")}</select></label>`;
}
function settings(group) {
  if (group === "shortcuts") {
    return `<fieldset class="shortcut-list"><legend>${words("在首页显示", "Show on Home")}</legend>${apps.map((app, i) =>
      `<label><input type="checkbox" data-shortcut="${app.image}" ${draft.shortcuts.includes(app.image) ? "checked" : ""}
        ${i === 0 ? "disabled" : ""}>${localName(app)}${i === 0 ? `<small>${words("固定", "Pinned")}</small>` : ""}</label>`).join("")}</fieldset>`;
  }
  if (group === "region") {
    const lang = words("界面语言", "Display language");
    return field(lang, choices("lang", lang, [["zh-CN", "简体中文"], ["en-US", "English"]])) +
      (platform === "Linux" ? field(words("时区", "Time zone"), `<strong>${zoneName()}</strong>`) :
        dropdown("zone", words("显示时区", "Display time zone"), timezones));
  }
  if (group === "appearance") {
    const mode = words("色彩模式", "Color mode"), shape = words("窗口边框", "Window frame");
    return field(mode, choices("mode", mode, [["full", words("全彩", "Full color")], ["classic", words("经典色", "Classic")]])) +
      dropdown("theme", words("全彩主题", "Full-color theme"), schemes, draft.mode === "classic") +
      field(shape, choices("shape", shape, [["rounded", words("圆角", "Rounded")], ["square", words("直角", "Square")]]));
  }
  const icons = words("应用图标", "App icons"), motion = words("切换页面时", "Page transitions");
  return field(icons, choices("icons", icons, [["image", words("图片", "Images")], ["ascii", words("字符", "ASCII")]])) +
    field(motion, choices("motion", motion, [["full", words("完整动效", "Full motion")], ["reduced", words("减少动效", "Reduced motion")]]));
}
function summary(group) {
  if (group === "region") return [languageName(), zoneName()];
  if (group === "appearance") return [themeName(), shapeName()];
  return [iconName(), motionName()];
}
function scope(group) {
  return group === "region" ? words("应用设置", "App settings") : words("个人偏好", "Personal preferences");
}
function summaryRows() {
  return `<div class="summary-rows">${groups.map(group =>
    `<button type="button" class="summary-row" data-action="edit-${group}">
      <span><small>${scope(group)}</small><b>${groupNames()[group]}</b></span>
      <span class="row-value">${summary(group).join(" · ")}</span><span class="chevron" aria-hidden="true">›</span>
    </button>`).join("")}</div>`;
}
function timeNow() {
  const options = {hour: "2-digit", minute: "2-digit", hourCycle: "h23"};
  if (platform !== "Linux") options.timeZone = draft.zone;
  return new Intl.DateTimeFormat("en-GB", options).format(new Date());
}
function icon(app) {
  return draft.icons === "image" ? `<img alt="" src="${assetRoot}${app.image}">` : `<pre aria-hidden="true" class="ascii-icon">${esc(app.ascii)}</pre>`;
}
function tiles(list) {
  return `<div class="tiles">${list.map(app => `<div class="tile">${icon(app)}<span>${localName(app)}</span></div>`).join("")}</div>`;
}
function sample(group) {
  if (group === "region") {
    const time = timeNow();
    return `<aside class="sample clock-sample"><small>${words("时钟预览", "Clock preview")}</small><strong>${time}</strong>
      <div class="day-track" style="--hour:${(Number(time.slice(0, 2)) + Number(time.slice(3)) / 60) / 24 * 100}%"></div>
      <div class="ruler"><span>00</span><span>06</span><span>12</span><span>18</span><span>24</span></div><p>${zoneName()}</p></aside>`;
  }
  if (group === "interaction") {
    return `<aside class="sample"><small>${words("应用预览", "App preview")}</small>${tiles(apps.slice(0,2))}
      ${button("replay", words("重播切换", "Replay transition"), "neutral")}</aside>`;
  }
  return `<aside class="sample palette-sample"><small>${words("窗口预览", "Window preview")}</small>
    <div class="mini-window"><b>TundraUX</b><div class="mini-line"></div><div class="mini-line short"></div><i></i></div>
    <div class="swatches">${["canvas","border","accent","text"].map(k => `<i style="background:${colors()[k]}"></i>`).join("")}</div><p>${themeName()} · ${shapeName()}</p></aside>`;
}
function account() {
  return `<span class="account"><span class="user-symbol" aria-hidden="true">◇</span> ${words("系统用户", "System user")} <b>demo</b></span>`;
}
function quick() {
  if (section) return `<div class="quick-editor"><div class="section-head"><small>${scope(section)}</small>
    <h2 id="screen-title" tabindex="-1">${groupNames()[section]}</h2></div><div class="editor-grid"><div class="fields">${settings(section)}</div>${sample(section)}</div></div>`;
  return `<div class="quick-layout"><section class="welcome">
    <pre class="mountain" aria-hidden="true">${mountain}</pre>
    <h2 id="screen-title" tabindex="-1">${words("欢迎来到 TundraUX", "Welcome to TundraUX")}</h2>${account()}
    </section><section class="quick-summary"><h3>${words("首次使用配置", "Your starting settings")}</h3>
    <p>${words("可以直接进入首页，也可以点开任意一项调整。", "Open Home now, or select a row to make changes.")}</p>${summaryRows()}</section></div>`;
}
function guided() {
  const titles = {
    region: words("选择语言与时间", "Choose your language and time"),
    appearance: words("选一个看着舒服的主题", "Choose a theme you like"),
    interaction: words("选择图标和页面动效", "Choose icons and motion"),
    review: words("准备进入首页", "Ready to open Home"),
  };
  const index = steps.indexOf(section);
  return `<div class="guided-layout"><nav class="step-rail" aria-label="${words("设置步骤", "Setup steps")}">
    <small>${words("设置进度", "Setup progress")}</small>
    <ol>${steps.map((s, i) => `<li><button type="button" data-action="step-${s}" ${i > index ? "disabled" : ""}
      ${i === index ? 'aria-current="step"' : ""}><span>${i < index ? "✓" : "0" + (i+1)}</span>${groupNames()[s]}</button></li>`).join("")}</ol>${account()}</nav>
    <section class="guided-body"><small class="step-count">${String(index+1).padStart(2,"0")} / 04</small>
    <h2 id="screen-title" tabindex="-1">${titles[section]}</h2>${section === "review" ? summaryRows() +
      `<p class="dashboard-note">${words("系统状态面板会使用当前账号的默认布局，以后可以在「系统状态」中调整。", "Your status dashboard starts with the layout for your account. You can edit it later in System Status.")}</p>` :
      `<div class="editor-grid"><div class="fields">${settings(section)}</div>${sample(section)}</div>`}</section></div>`;
}
function home(done) {
  return `<div class="home-layout ${done ? "done" : ""}"><section class="desktop">
    <div class="desktop-title"><h2 id="screen-title" tabindex="-1">${words("首页", "Home")}</h2>${account()}</div>
    <h3>${words("应用快捷方式", "App shortcuts")}</h3>${tiles(apps.filter(app => draft.shortcuts.includes(app.image)))}
    ${done ? `<p class="success" role="status"><b>✓</b> ${words("首次配置预览完成", "First-run preview complete")}</p>` : ""}
    </section>${done ? "" : `<aside class="dock"><h3>${words("调整我的首页", "Set up my Home")}</h3>
      <div class="dock-tabs" role="group" aria-label="${words("设置分类", "Settings groups")}">${["shortcuts","appearance","interaction","region"].map((s,i) =>
        `<button data-action="edit-${s}" aria-pressed="${s === section}">${[words("快捷方式","Shortcuts"),words("外观","Look"),words("体验","Behavior"),words("地区","Region")][i]}</button>`).join("")}</div>
      <div class="fields">${settings(section)}</div></aside>`}</div>`;
}
function footer() {
  const editQuick = variant === "quick" && !!section;
  const nextGuided = variant === "guided" && section !== "review";
  const back = !finished && (editQuick || (variant === "guided" && section !== "region"));
  const primary = finished ? words("重新体验", "Start again") : editQuick ? words("返回概览", "Back to overview") :
    editingReview ? words("返回确认", "Back to review") : nextGuided ? words("下一步", "Next") :
    variant === "home" ? words("完成布置", "Finish setup") : words("进入首页", "Open Home");
  return `<footer class="actions">${finished ? "<span></span>" : button("defaults", key("F9") + words("默认外观并进入", "Use default look & open"), "quiet")}
    <div>${back && !editQuick && !editingReview ? button("back", words("上一步", "Back"), "neutral") : ""}${button("next", key("F10") + primary + ' <span aria-hidden="true">→</span>', "primary")}</div></footer>`;
}
function terminal() {
  const css = Object.entries(colors()).map(([k,v]) => `--${k}:${v}`).join(";");
  const title = finished || variant === "home" ? words("首页", "Home") : words("首次启动", "First run");
  return `<article class="terminal ${draft.motion === "reduced" ? "reduced" : ""}" lang="${draft.lang}" style="${css};--radius:${draft.shape === "rounded" ? "9px" : "0"}">
    <header class="term-bar"><b>TundraUX</b><span>${title}</span><time>${timeNow()}</time></header>
    <div class="window"><div class="term-content">${finished ? home(true) : variant === "quick" ? quick() : variant === "guided" ? guided() : home(false)}</div>
    ${footer()}</div><div class="window-bar"><i></i>${title}</div></article>`;
}
function render(focus = null) {
  root.innerHTML = `<header class="mast"><div class="brand"><i class="brand-symbol" aria-hidden="true">▞</i><b>TundraUX</b><span>/</span> 设计预览</div>
    <span class="sandbox-note"><i></i> 本地交互样稿</span></header>
    <div class="page-head"><h1>首次启动配置</h1><div class="review-controls"><label>模拟平台
    <select id="platform">${["Windows","Linux","macOS"].map(p => `<option ${p === platform ? "selected" : ""}>${p}</option>`).join("")}</select></label>
    ${button("reset", "↺ 重置预览", "reset")}</div></div>
    <nav class="concepts" aria-label="选择设计方案">${Object.entries(variants).map(([id, [letter,name,description,file]]) =>
      `<a href="${file}?platform=${platform}" ${id === variant ? 'aria-current="page"' : ""}><span class="letter">${letter}</span>
      <span><b>${name}</b><small>${description}</small></span></a>`).join("")}</nav>
    ${terminal()}<div class="review-note"><span>示例账号 <b>demo</b> · 选择仅在当前预览中生效。</span><span><kbd>Tab</kbd> 移动焦点 <kbd>Enter</kbd> 操作</span></div>`;
  if (focus) root.querySelector(focus)?.focus({preventScroll:true});
}
function reset() {
  draft = initial();
  finished = false;
  section = firstSection;
  editingReview = false;
}
function activate(action) {
  if (action === "replay") {
    if (draft.motion === "full" && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      root.querySelector(".sample .tiles")?.animate([{opacity:0, transform:"translateX(-8px)"},{opacity:1, transform:"none"}], 220);
    }
    return;
  }
  if (action === "reset" || (action === "next" && finished)) reset();
  else if (action === "defaults") { Object.assign(draft, defaultLook()); finished = true; }
  else if (action.startsWith("edit-") || action.startsWith("step-")) {
    editingReview = variant === "guided" && section === "review" && action.startsWith("edit-");
    section = action.slice(5);
  } else if ((action === "back" || action === "next") && editingReview) {
    section = "review";
    editingReview = false;
  } else if (action === "back") {
    if (variant === "quick") section = "";
    if (variant === "guided") section = steps[Math.max(0, steps.indexOf(section)-1)];
  } else if (action === "next") {
    if (variant === "quick" && section) section = "";
    else if (variant === "guided" && section !== "review") section = steps[steps.indexOf(section)+1];
    else finished = true;
  }
  const dockTab = variant === "home" && action.startsWith("edit-");
  render(dockTab ? `[data-action="${action}"]` : "#screen-title");
  if (draft.motion === "full" && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    root.querySelector(dockTab ? ".dock .fields" : ".term-content").animate([{opacity:.45},{opacity:1}], 160);
  }
}
root.addEventListener("click", event => {
  const el = event.target.closest("button");
  if (!el) return;
  if (el.dataset.action) activate(el.dataset.action);
  else if (el.dataset.field) {
    draft[el.dataset.field] = el.dataset.value;
    render(`[data-field="${el.dataset.field}"][data-value="${el.dataset.value}"]`);
  }
});
root.addEventListener("change", event => {
  const el = event.target;
  if (el.id === "platform") {
    platform = el.value;
    reset();
    render("#platform");
  } else if (el.dataset.shortcut) {
    const shortcut = el.dataset.shortcut;
    if (el.checked) draft.shortcuts.push(shortcut);
    else draft.shortcuts = draft.shortcuts.filter(item => item !== shortcut);
    render(`[data-shortcut="${shortcut}"]`);
  } else if (el.dataset.field) {
    draft[el.dataset.field] = el.value;
    render(`select[data-field="${el.dataset.field}"]`);
  }
});
document.addEventListener("keydown", event => {
  if (event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (event.key === "Enter" && event.target.matches("input[data-shortcut]")) {
    event.preventDefault();
    event.target.click();
  } else if (event.key === "F10" || (event.key === "F9" && !finished)) {
    event.preventDefault();
    activate(event.key === "F10" ? "next" : "defaults");
  } else if (event.altKey && event.key === "ArrowLeft" && !finished &&
    ((variant === "quick" && section) || (variant === "guided" && (editingReview || section !== "region")))) {
    event.preventDefault();
    activate("back");
  }
});
render();
