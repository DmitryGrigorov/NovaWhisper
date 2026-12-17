// Run with node --test apps/desktop/tests/ui.test.cjs. No webview or microphone required.
const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");

function element() {
  return {
    value: "", textContent: "", options: [], selectedOptions: [], dataset: {}, style: {},
    classList: { toggle() {}, add() {}, remove() {}, contains() { return false; } },
    addEventListener(name, handler) { this[name] = handler; },
    append() {}, appendChild() {}, prepend() {}, replaceChildren() {}, setAttribute() {}, removeAttribute() {},
  };
}

// Execute the actual inline scripts against a minimal DOM and an in-memory Tauri bridge.
async function open(name, storage = new Map()) {
  const html = readFileSync(join(__dirname, "../ui", name + ".html"), "utf8");
  const refs = new Map();
  const el = id => {
    if (!refs.has(id)) refs.set(id, element());
    return refs.get(id);
  };
  const document = {
    ...element(), body: element(), documentElement: element(),
    createTreeWalker: () => ({ nextNode: () => null }),
    getElementById: el, querySelector: el, createElement: element,
    querySelectorAll: selector => selector === ".nav-item"
      ? ["home", "local", "dictation", "text", "engine", "system"]
        .map(page => ({ ...element(), dataset: { page } })) : [],
  };
  const copied = [];
  let emit;
  const tauri = {
    core: {
      async invoke(command, args) {
        switch (command) {
          case "get_config": return { ui_language: "en", language: "auto", hotkey: "ctrl+space" };
          case "list_microphones": return [];
          case "local_setup_info": return { gateway: "bundled gateway test", version: "test" };
          case "copy_transcript": return copied.push(args.text);
          default: throw Error(command);
        }
      },
    },
    event: { listen(_, handler) { emit = payload => handler({ payload }); } },
  };
  vm.runInNewContext(html.split("<script>")[1].split("</script>")[0], {
    window: { __TAURI__: tauri }, document, NodeFilter: {}, navigator: { language: "en" },
    localStorage: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
    setTimeout() {}, clearTimeout() {}, setInterval() {},
  });
  await new Promise(resolve => setImmediate(resolve));
  return { el, emit, copied, document };
}

test("failed recognition stays visible after capture stops", async () => {
  const main = await open("index");
  const hud = await open("hud");
  for (const view of [main, hud]) {
    view.emit({ kind: "status", session: 1, recording: true });
    view.emit({ kind: "error", session: 1, message: "offline" });
    view.emit({ kind: "status", session: 1, recording: false });
  }
  await Promise.resolve();
  assert.equal(main.el("appState").textContent, "Needs attention");
  assert.equal(main.el("status").textContent, "offline");
  assert.match(hud.el("#text span").textContent, /offline/);
});

test("late results stay in history without interrupting a new recording", async () => {
  const main = await open("index");
  const hud = await open("hud");
  for (const view of [main, hud]) {
    view.emit({ kind: "status", session: 2, recording: true });
    view.emit({ kind: "final", session: 1, text: "first" });
    view.emit({ kind: "error", session: 1, message: "late error" });
  }
  assert.equal(hud.el("stop").disabled, false);
  assert.equal(main.el("appState").textContent, "Recording");
  assert.equal(main.el("restartGateway").disabled, true);
  main.emit({ kind: "copy-latest" });
  assert.deepEqual(main.copied, ["first"]);
});

test("latest follows session order, survives reopening and respects Clear", async () => {
  const storage = new Map();
  const main = await open("index", storage);
  main.emit({ kind: "final", session: 2, text: "new" });
  main.emit({ kind: "final", session: 1, text: "old" });
  const reopened = await open("index", storage);
  reopened.emit({ kind: "copy-latest" });
  reopened.el("clearClipboard").click();
  reopened.emit({ kind: "copy-latest" });
  assert.deepEqual(reopened.copied, ["new"]);
});

test("restore page and release shortcut capture on Tab and blur", async () => {
  const { el, document } = await open("index", new Map([["whispr-page", "engine"]]));
  assert.equal(el("pageTitle").textContent, "Speech engine");
  el("hotkey").focus();
  el("hotkey").keydown({ key: "Tab" });
  el("hotkey").blur();
  document.keydown({ key: "1", ctrlKey: true, preventDefault() {} });
  assert.equal(el("pageTitle").textContent, "Home");
  assert.equal(el("hotkey").value, "ctrl+space");
});
