"use strict";

// what stands above the viewer for each part. The rest comes from demos/<slug>/
const PARTS = {
  "wall-bracket": "An L-bracket with a gusset and four countersunk holes for M4 screws. It prints with its back on the bed and needs no supports.",
  "sensor-enclosure": "A base with four posts for a circuit board and a USB-C opening, and a lid whose two arms click into windows. The check measures the gap between them.",
  "barrel-hinge": "Two leaves that leave the printer as one piece and turn on hidden cones. Cut it open with Cross-section to see them.",
  "spur-gears": "An 18-tooth pinion and a 36-tooth wheel on the pins of a frame. Building the model already proves that both turn freely.",
};

/* ---- tabs, with the arrow keys as well */
function select(tab) {
  for (const other of tab.closest("[role=tablist]").querySelectorAll("[role=tab]")) {
    const on = other === tab;
    other.setAttribute("aria-selected", String(on));
    other.tabIndex = on ? 0 : -1;
    if (!other.dataset.demo) document.getElementById(other.getAttribute("aria-controls")).hidden = !on;
  }
  if (tab.dataset.demo) show(tab);
}

for (const list of document.querySelectorAll("[role=tablist]")) {
  const tabs = [...list.querySelectorAll("[role=tab]")];
  list.addEventListener("click", (event) => {
    const tab = event.target.closest("[role=tab]");
    if (tab) select(tab);
  });
  list.addEventListener("keydown", (event) => {
    const at = tabs.indexOf(document.activeElement);
    const next = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: tabs.length - 1 }[event.key];
    if (at < 0 || next === undefined) return;
    event.preventDefault();
    const tab = tabs[(next + tabs.length) % tabs.length];
    tab.focus();
    select(tab);
  });
}

for (const button of document.querySelectorAll("[data-open]")) {
  button.addEventListener("click", () => {
    const tab = document.getElementById(button.dataset.open);
    select(tab);
    tab.focus();
  });
}

/* ---- copy */
for (const button of document.querySelectorAll(".copy")) {
  let resetTimer;
  button.setAttribute("aria-live", "polite");
  button.addEventListener("click", async () => {
    const code = button.parentElement.querySelector("code");
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = "Copied";
    } catch {
      // without the right to write, the text is at least selected
      getSelection().selectAllChildren(code);
      button.textContent = "Selected";
    }
    clearTimeout(resetTimer);
    resetTimer = setTimeout(() => { button.textContent = "Copy"; }, 1600);
  });
}

/* ---- colors for .fcad and for the answer of `check`. Everything goes in as text, never as HTML */
const TOKENS = [
  ["c", /\/\/.*/y],
  ["s", /"(?:[^"\\]|\\.)*"/y],
  ["n", /\b\d+(?:\.\d+)?(?:[a-z]+\d*)?\b/y],
  ["w", /\b(?:input|let|fn|for|in|with|if|else|match|enum|struct|return|true|false)\b/y],
  ["t", /\b[A-Z][A-Za-z0-9]*\b/y],
  ["", /[A-Za-z_]\w*|\s+|./y],
];

function span(kind, text) {
  if (!kind) return document.createTextNode(text);
  const node = document.createElement("span");
  node.className = kind;
  node.textContent = text;
  return node;
}

function colored(source) {
  const out = document.createDocumentFragment();
  for (let at = 0; at < source.length;) {
    for (const [kind, pattern] of TOKENS) {
      pattern.lastIndex = at;
      const found = pattern.exec(source);
      if (!found) continue;
      out.append(span(kind, found[0]));
      at = pattern.lastIndex;
      break;
    }
  }
  return out;
}

function answered(text) {
  const out = document.createDocumentFragment();
  for (const line of text.trimEnd().split("\n")) {
    const word = /^(holds|warns|ok)\b/.exec(line)?.[0] ?? "";
    out.append(span(word, word), line.slice(word.length) + "\n");
  }
  return out;
}

/* ---- the parts */
const byId = (id) => document.getElementById(id);
let shown = "";

async function fill(node, slug, file, paint) {
  try {
    const answer = await fetch(`demos/${slug}/${file}`);
    if (!answer.ok) throw new Error(String(answer.status));
    const text = await answer.text();
    if (shown === slug) node.replaceChildren(paint(text));
  } catch {
    if (shown !== slug) return;
    const link = document.createElement("a");
    link.href = `demos/${slug}/${file}`;
    link.textContent = file;
    node.replaceChildren("This did not load. Open ", link, " by itself.");
  }
  node.parentElement.scrollTop = 0;
}

function show(tab) {
  const slug = tab.dataset.demo;
  if (slug === shown) return;
  const first = shown === "";
  shown = slug;
  const folder = `demos/${slug}`;
  byId("demo").setAttribute("aria-labelledby", tab.id);
  byId("demo-about").textContent = PARTS[slug];
  byId("demo-open").href = `${folder}/viewer.html`;
  byId("demo-get").href = `${folder}/model.fcad`;
  byId("demo-get").download = `${slug}.fcad`;
  byId("demo-views").href = `${folder}/preview.png`;
  byId("demo-command").textContent = `feruscad check ${slug}.fcad`;
  fill(byId("demo-source"), slug, "model.fcad", colored);
  fill(byId("demo-check"), slug, "check.txt", answered);
  if (first) return;
  const view = byId("demo-view");
  view.title = `Interactive 3D view: ${tab.textContent}`;
  view.closest(".stage").querySelector(".shield")?.removeAttribute("hidden");
  // Replace the frame without adding a browser history entry when its location is accessible.
  try {
    view.contentWindow.location.replace(new URL(`${folder}/viewer.html`, location.href));
  } catch {
    view.src = `${folder}/viewer.html`;
  }
}
show(document.querySelector("[data-demo][aria-selected=true]"));

/* ---- inside of the page the model gets the room of the list of parts, which its button brings back */
for (const frame of document.querySelectorAll(".stage iframe")) {
  const tidy = () => {
    const view = frame.contentDocument;
    if (view?.getElementById("legend")?.classList.contains("collapsed") === false) view.getElementById("btnLegend")?.click();
  };
  frame.addEventListener("load", tidy);
  if (frame.contentDocument?.readyState === "complete") tidy();
}

/* ---- a viewer must not catch somebody who only scrolls past */
const touch = matchMedia("(hover: none)").matches;
for (const frame of document.querySelectorAll(".stage iframe")) {
  if (touch) {
    const shield = document.createElement("button");
    shield.type = "button";
    shield.className = "shield";
    shield.append(span("label", "Tap to turn the model"));
    shield.addEventListener("click", () => { shield.hidden = true; });
    frame.after(shield);
    // back in place once the viewer is out of sight
    new IntersectionObserver(([seen]) => { if (!seen.isIntersecting) shield.hidden = false; }).observe(frame);
    continue;
  }
  // with a mouse the wheel scrolls the page until somebody clicks into the viewer
  let inside = false;
  const guard = () => {
    // a page that is opened as a file may not look into its frames
    if (!frame.contentDocument) return;
    const view = frame.contentWindow;
    inside = false;
    view.addEventListener("pointerdown", () => { inside = true; }, true);
    view.addEventListener("wheel", (event) => {
      if (inside || event.ctrlKey) return;
      event.stopImmediatePropagation();
    }, { capture: true, passive: true });
  };
  frame.addEventListener("load", guard);
  if (frame.contentDocument?.readyState === "complete") guard();
  frame.addEventListener("mouseleave", () => { inside = false; });
}
