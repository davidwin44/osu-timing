"use strict";

// The interface only displays results. All parsing, matching, calibration,
// storage and folder watching happen in the Rattle backend.
const tauri = window.__TAURI__;
const invoke = tauri.core.invoke;
const $ = (id) => document.getElementById(id);

const state = {
  replay: null,
  map: null,
  detected: false,
  busy: false,
  queued: null,
  result: null,
  calibration: null,
  settings: null,
  watch: { type: "searching" },
  latestDetection: 0,
  live: null,
};

function fileName(path) {
  return path ? path.split(/[\\/]/).pop() : null;
}

function offsetValue() {
  if (state.settings && state.settings.autoApply) return null;
  const text = $("offset").value.trim();
  if (!/^[+-]?\d+$/.test(text)) return null;
  const value = Number(text);
  return value >= -500 && value <= 500 ? value : null;
}

async function analyze() {
  if (!state.replay) return;
  state.busy = true;
  state.result = null;
  render();
  try {
    const response = JSON.parse(await invoke("analyze", { replay: state.replay, map: state.map, offset: offsetValue() }));
    state.result = response.analysis;
    state.calibration = response.calibration;
  } catch (error) {
    state.result = { ok: false, error: String(error) };
  }
  state.busy = false;
  if (state.queued) {
    const next = state.queued;
    state.queued = null;
    openDetected(next);
    return;
  }
  render();
}

function openDetected(message) {
  if (state.busy) {
    state.queued = message;
    return;
  }
  state.replay = message.path;
  state.map = null;
  state.detected = true;
  state.result = message.result.analysis;
  state.calibration = message.result.calibration;
  render();
  refreshCalibration();
}

function openPaths(paths) {
  const replay = paths.filter((path) => /\.osr$/i.test(path)).pop();
  const map = paths.filter((path) => /\.osu$/i.test(path)).pop();
  if (replay) {
    if (replay !== state.replay) state.map = null;
    state.replay = replay;
    state.detected = false;
  }
  if (map) state.map = map;
  if (replay || map) analyze();
}

async function pickReplay() {
  const path = await tauri.dialog.open({ title: "Open an osu! replay", filters: [{ name: "osu! replay", extensions: ["osr"] }] });
  if (path) openPaths([path]);
}

async function pickMap() {
  const path = await tauri.dialog.open({ title: "Open the matching beatmap", filters: [{ name: "osu! beatmap", extensions: ["osu"] }] });
  if (path) openPaths([path]);
}

let calibrationRequest = 0;

async function refreshCalibration() {
  // Typing sends a request per keystroke. Only the newest answer is shown.
  const request = ++calibrationRequest;
  const calibration = JSON.parse(await invoke("calibration", { offset: offsetValue() }));
  if (request !== calibrationRequest) return;
  state.calibration = calibration;
  renderCalibration();
}

function renderWatch() {
  const enabled = state.settings ? state.settings.enabled : true;
  $("watch-enabled").checked = enabled;
  $("auto-apply").checked = state.settings ? state.settings.autoApply : true;
  const status = $("watch-status");
  const watch = state.watch;
  let message = "Looking for the osu! folder…";
  let tone = "muted";
  if (!enabled || watch.type === "paused") {
    message = "Automatic detection is paused.";
  } else if (watch.type === "status" && watch.folders.length) {
    message = "Watching osu!stable";
    tone = "centered";
  } else if (watch.type === "status") {
    message = "No osu!stable replay folder found. Choose it in Watch settings.";
    tone = "warn";
  }
  status.textContent = message;
  status.className = tone;
  status.title = watch.folders ? watch.folders.join("\n") : "";
}

function renderSetup() {
  const replay = $("choose-replay");
  replay.textContent = state.detected ? "Automatically detected" : fileName(state.replay) || "Choose .osr replay";
  replay.title = state.replay || "";
  const found = state.result && state.result.ok ? state.result.mapPath : null;
  const map = state.map || found;
  $("choose-map").textContent = fileName(map) || "Find automatically or browse";
  $("choose-map").title = map || "";
  $("auto-map").hidden = !state.map;
  $("analyze").disabled = !state.replay || state.busy;
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function renderCalibration() {
  const calibration = state.calibration;
  if (!calibration) return;
  const songs = calibration.songs;
  const min = calibration.minSongs;
  const automatic = state.settings && state.settings.autoApply;
  $("songs").textContent = !calibration.player
    ? "Play three different songs to start calibrating."
    : songs < min ? `${songs} of ${min} songs collected · ${calibration.player}` : `Based on ${songs} different songs · ${calibration.player}`;
  $("reset").hidden = songs === 0;

  const advice = $("advice");
  advice.replaceChildren();
  const kind = calibration.advice.kind;
  if (kind === "collecting") {
    const remaining = calibration.advice.remaining;
    advice.append(element("p", "", `Play ${remaining} more ${remaining === 1 ? "song" : "songs"} with the same audio settings and 0 ms local offset.`));
  } else if (kind === "centered") {
    advice.append(element("p", "big", "Keep your current universal offset"));
  } else if (kind === "mixed") {
    advice.append(element("p", "", "Timing varies across songs. Keep your current universal offset and collect more plays."));
  } else if (kind === "adjust") {
    const { median, delta, target } = calibration.advice;
    const heading = target === null
      ? `${delta < 0 ? "Decrease" : "Increase"} by ${Math.abs(delta)} ms`
      : `Try ${target > 0 ? "+" : ""}${target} ms`;
    advice.append(element("p", "big", heading));
    const timing = `Median ${Math.abs(median).toFixed(1)} ms ${median < 0 ? "early" : "late"} across songs.`;
    advice.append(element("p", "", automatic ? timing : `${timing} Change Universal offset in osu!'s audio settings.`));
    advice.append(element("p", "muted", automatic
      ? "Auto-apply changes the setting from plays it detects. To change it yourself, turn off Apply offset when osu!stable closes."
      : "Start a new calibration after changing the setting."));
  }

  const excluded = state.result && state.result.ok ? state.result.excluded : null;
  $("excluded").hidden = !excluded;
  $("excluded").textContent = excluded || "";
  $("offset-row").hidden = automatic || songs < min;
  const text = $("offset").value.trim();
  $("offset-error").hidden = automatic || !text || offsetValue() !== null;
  $("warning").hidden = !calibration.warning;
  $("warning").textContent = calibration.warning || "";
  $("auto-status").textContent = calibration.autoStatus;
}

function histogram(errors) {
  const bins = 17;
  const zero = Math.floor(bins / 2);
  const extent = Math.max(0, ...errors.map(Math.abs));
  const step = Math.max(5, Math.ceil(extent / zero / 5) * 5);
  const counts = new Array(bins).fill(0);
  for (const error of errors) {
    const index = Math.min(bins - 1, Math.max(0, Math.round(error / step) + zero));
    counts[index] += 1;
  }
  const peak = Math.max(1, ...counts);
  const chart = element("div", "histogram");
  const bars = element("div", "bars");
  counts.forEach((count, index) => {
    const bin = element("div", "bin");
    if (count) {
      const bar = element("div");
      bar.style.height = `${(count / peak) * 100}%`;
      bar.style.background = `var(--${index < zero ? "early" : index > zero ? "late" : "accent"})`;
      const middle = (index - zero) * step;
      bin.title = `${count} ${count === 1 ? "tap" : "taps"} near ${middle > 0 ? "+" : ""}${middle} ms`;
      bin.append(bar);
    }
    bars.append(bin);
  });
  const axis = element("div", "axis");
  axis.append(element("span", "", `−${step * zero} ms`), element("span", "", "0 ms"), element("span", "", `+${step * zero} ms`));
  chart.append(bars, axis);
  return chart;
}

function renderResult() {
  const card = $("result");
  card.replaceChildren();
  const result = state.result;
  if (!result) {
    const empty = element("div", "empty");
    if (state.busy) {
      empty.append(element("div", "spinner"), element("h2", "", "Analyzing replay…"),
        element("p", "muted", "Finding the matching beatmap and measuring circle taps."));
    } else {
      const mark = element("div", "mark large");
      mark.append(element("i"), element("i"), element("i"));
      const watching = state.watch.type === "status" && state.watch.folders.length && state.settings && state.settings.enabled;
      empty.append(mark);
      if (watching) {
        empty.append(element("h2", "", "Waiting for a finished play"), element("p", "muted", "Keep osu! Timing open while you play."));
      } else {
        empty.append(element("h2", "", "Open a finished replay"), element("p", "muted", "Drop an .osr here or choose a replay file."),
          element("p", "muted", "You can also drop the matching .osu."));
      }
    }
    card.append(empty);
    return;
  }
  if (!result.ok) {
    card.append(element("h2", "", "Replay could not be analyzed"), element("p", "warn", result.error));
    return;
  }
  card.append(element("h2", "", "Tap timing"), element("p", "muted", `${result.title}  ·  ${result.difficulty}`));
  if (result.median === null) {
    card.append(element("p", "", "No unambiguous circle taps were found. Try a more spaced-out difficulty."));
    return;
  }
  const direction = result.median < -3 ? "early" : result.median > 3 ? "late" : "centered";
  const median = element("div", `median ${direction}`);
  median.append(element("strong", "", `${Math.abs(result.median).toFixed(1)} ms`), element("span", "", direction));
  const speed = result.rate.toFixed(2);
  card.append(median, element("p", "muted", `Median tap error across ${result.matched} of ${result.circles} circles  ·  ${speed}× speed`));
  card.append(histogram(result.errors));
  const metrics = element("div", "metrics");
  const percent = (value) => `${Math.round((value * 100) / result.matched)}%`;
  metrics.append(element("span", "early", `Early  ${percent(result.early)}`), element("span", "centered", `Within 3 ms  ${percent(result.centered)}`),
    element("span", "late", `Late  ${percent(result.late)}`));
  card.append(metrics);
}

function render() {
  renderLive();
  renderWatch();
  renderSetup();
  renderCalibration();
  renderResult();
}

// Watch settings dialog.
let draftFolder = null;

function renderDraft() {
  $("custom-folder").textContent = draftFolder || "None";
  $("clear-folder").disabled = !draftFolder;
}

function openSettings() {
  draftFolder = state.settings.folder;
  $("player").value = state.settings.player;
  $("default-folder").textContent = state.settings.defaultFolder || "not found";
  $("detected-line").hidden = !state.settings.detectedFolder;
  $("detected-folder").textContent = state.settings.detectedFolder || "";
  $("settings-error").hidden = true;
  renderDraft();
  $("settings").showModal();
}

async function saveSettings(enabled, folder, player, autoApply = state.settings.autoApply) {
  try {
    state.settings = JSON.parse(await invoke("update_settings", { enabled, folder, player, autoApply }));
    await refreshCalibration();
    return null;
  } catch (error) {
    return String(error);
  }
}

$("settings").addEventListener("submit", async (event) => {
  if (event.submitter && event.submitter.value === "apply") {
    event.preventDefault();
    const error = await saveSettings(state.settings.enabled, draftFolder, $("player").value);
    if (error) {
      $("settings-error").textContent = error;
      $("settings-error").hidden = false;
      return;
    }
    $("settings").close();
    render();
  }
});

$("choose-folder").addEventListener("click", async () => {
  const folder = await tauri.dialog.open({ title: "Choose the osu!stable folder", directory: true });
  if (folder) {
    draftFolder = folder;
    renderDraft();
  }
});
$("clear-folder").addEventListener("click", () => {
  draftFolder = null;
  renderDraft();
});

$("watch-enabled").addEventListener("change", async (event) => {
  const error = await saveSettings(event.target.checked, state.settings.folder, state.settings.player);
  if (error) $("watch-status").textContent = error;
  render();
});
$("auto-apply").addEventListener("change", async (event) => {
  const error = await saveSettings(state.settings.enabled, state.settings.folder, state.settings.player, event.target.checked);
  render();
  if (error) $("auto-status").textContent = error;
});
$("watch-settings").addEventListener("click", openSettings);
$("open-replay").addEventListener("click", pickReplay);
$("choose-replay").addEventListener("click", pickReplay);
$("choose-map").addEventListener("click", pickMap);
$("auto-map").addEventListener("click", () => {
  state.map = null;
  analyze();
});
$("analyze").addEventListener("click", analyze);
$("reset").addEventListener("click", async () => {
  state.calibration = JSON.parse(await invoke("reset_calibration", { offset: offsetValue() }));
  $("offset").value = "";
  renderCalibration();
});
$("offset").addEventListener("input", refreshCalibration);
document.addEventListener("keydown", (event) => {
  if (event.ctrlKey && event.key.toLowerCase() === "o") {
    event.preventDefault();
    pickReplay();
  }
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

// Live dashboard, fed by the memory reader in src/live.rt.
const LIVE_STATES = {
  notRunning: ["osu! not running", ""],
  unavailable: ["Live data not found", "warn"],
  idle: ["Not playing", ""],
  playing: ["Playing", "playing"],
  results: ["Results", "results"],
};

function signed(value, digits = 1) {
  return `${value > 0 ? "+" : value < 0 ? "−" : ""}${Math.abs(value).toFixed(digits)}`;
}

function medianOf(values) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

function clock(ms) {
  const seconds = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

const SVG = "http://www.w3.org/2000/svg";

function svgElement(tag, attributes) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
  return node;
}

// The pp graph: pp on the y axis with gridlines, play time on the x axis,
// the if-FC line, drop markers, and a readout that follows the pointer.
const ppGraph = { pp: null, hoverX: null };

function niceStep(range) {
  const rough = range / 4;
  const power = 10 ** Math.floor(Math.log10(rough));
  const fraction = rough / power;
  return (fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 5 ? 5 : 10) * power;
}

function drawPpGraph(pp) {
  ppGraph.pp = pp;
  const graph = $("pp-graph");
  graph.replaceChildren();
  const points = pp.graph;
  const width = Math.max(200, graph.clientWidth);
  const height = graph.clientHeight || 150;
  graph.setAttribute("viewBox", `0 0 ${width} ${height}`);
  const left = 46;
  const right = 10;
  const top = 10;
  const bottom = 20;
  if (!points.length) {
    ppGraph.scale = null;
    return;
  }

  const start = points[0][0];
  const end = Math.max(points[points.length - 1][0], start + 10000);
  const highest = Math.max(1, ...points.map((point) => Math.max(point[1], point[2])));
  const step = niceStep(highest);
  const max = Math.ceil((highest * 1.04) / step) * step;
  const x = (time) => left + ((time - start) / (end - start)) * (width - left - right);
  const y = (value) => height - bottom - (value / max) * (height - top - bottom);
  ppGraph.scale = { x, y, start, end, left, right, top, bottom, width, height };

  for (let value = 0; value <= max + step / 2; value += step) {
    graph.append(svgElement("line", { class: "grid", x1: left, x2: width - right, y1: y(value), y2: y(value) }));
    const label = svgElement("text", { class: "tick", x: left - 6, y: y(value) + 4, "text-anchor": "end" });
    label.textContent = `${Number(value.toFixed(1))}pp`;
    graph.append(label);
  }
  for (const [time, anchor] of [[start, "start"], [(start + end) / 2, "middle"], [end, "end"]]) {
    const label = svgElement("text", { class: "tick", x: x(time), y: height - 5, "text-anchor": anchor });
    label.textContent = clock(time);
    graph.append(label);
  }

  const line = points.map(([time, value], index) => `${index ? "L" : "M"}${x(time).toFixed(1)},${y(value).toFixed(1)}`).join("");
  const last = points[points.length - 1];
  graph.append(svgElement("path", { class: "area", d: `${line}L${x(last[0]).toFixed(1)},${y(0)}L${x(start).toFixed(1)},${y(0)}Z` }));
  // The most pp still possible falls with every mistake and meets the pp line at the end.
  const maxLine = points.map(([time, , max], index) => `${index ? "L" : "M"}${x(time).toFixed(1)},${y(max).toFixed(1)}`).join("");
  graph.append(svgElement("path", { class: "max", d: maxLine }));
  graph.append(svgElement("path", { class: "line", d: line }));
  for (const drop of pp.drops) {
    graph.append(svgElement("circle", { class: "drop", cx: x(drop.time), cy: y(drop.after), r: 3.5 }));
  }
  drawPpHover();
}

// Shows the pp at the graph point nearest the pointer.
function drawPpHover() {
  const graph = $("pp-graph");
  const tip = $("pp-tip");
  graph.querySelectorAll(".cursor, .cursor-dot").forEach((node) => node.remove());
  const scale = ppGraph.scale;
  const pp = ppGraph.pp;
  if (ppGraph.hoverX === null || !scale || !pp || !pp.graph.length) {
    tip.hidden = true;
    return;
  }
  const points = pp.graph;
  const time = scale.start + ((ppGraph.hoverX - scale.left) / (scale.width - scale.left - scale.right)) * (scale.end - scale.start);
  let nearest = points[0];
  for (const point of points) {
    if (Math.abs(point[0] - time) < Math.abs(nearest[0] - time)) nearest = point;
  }
  const [pointTime, value, max] = nearest;
  const cx = scale.x(pointTime);
  graph.append(svgElement("line", { class: "cursor", x1: cx, x2: cx, y1: scale.top, y2: scale.height - scale.bottom }));
  graph.append(svgElement("circle", { class: "max-dot", cx, cy: scale.y(max), r: 3.5 }));
  graph.append(svgElement("circle", { class: "cursor-dot", cx, cy: scale.y(value), r: 4.5 }));

  tip.replaceChildren(
    element("span", "", `${clock(pointTime)}  `),
    element("strong", "", `${value.toFixed(1)}pp`),
    element("span", "max", `  max ${max.toFixed(1)}pp`),
  );
  const drop = pp.drops.find((entry) => Math.abs(entry.time - pointTime) <= 250);
  if (drop) tip.append(element("span", "why", `  ${drop.reason} −${(drop.before - drop.after).toFixed(1)}pp`));
  tip.hidden = false;
  const box = graph.getBoundingClientRect();
  const pixel = (cx / scale.width) * box.width;
  const tipWidth = tip.offsetWidth;
  tip.style.left = `${Math.min(Math.max(0, pixel - tipWidth / 2), box.width - tipWidth)}px`;
}

$("pp-graph").addEventListener("pointermove", (event) => {
  const box = event.currentTarget.getBoundingClientRect();
  const scale = ppGraph.scale;
  ppGraph.hoverX = scale ? ((event.clientX - box.left) / box.width) * scale.width : null;
  drawPpHover();
});
$("pp-graph").addEventListener("pointerleave", () => {
  ppGraph.hoverX = null;
  drawPpHover();
});
window.addEventListener("resize", () => {
  if (ppGraph.pp && !$("pp-panel").hidden) drawPpGraph(ppGraph.pp);
});

// pp so far, if-FC and SS values, a graph of pp over the play, and why it dropped.
function renderPp(live) {
  const pp = live.pp;
  const playing = Boolean(live.play);
  $("live-stars").hidden = !pp || !pp.found || playing;
  if (pp && pp.found && !playing && pp.stars !== undefined) {
    $("live-stars").textContent = `${pp.stars.toFixed(2)}★ · SS ${pp.ss.toFixed(0)}pp without mods`;
  } else if (pp && !pp.found && !playing) {
    $("live-stars").hidden = false;
    $("live-stars").textContent = "pp unavailable: this map's .osu file was not found in osu!.db.";
  }

  const panel = $("pp-panel");
  panel.hidden = !playing || !pp || !pp.found || pp.stars === undefined;
  if (panel.hidden) return;

  $("pp-now").textContent = pp.pp === undefined ? "0.0" : pp.pp.toFixed(1);
  $("pp-fc").textContent = pp.fc === undefined ? "–" : `${pp.fc.toFixed(1)}pp`;
  $("pp-max").textContent = pp.max === undefined ? `${pp.ss.toFixed(1)}pp` : `${pp.max.toFixed(1)}pp`;
  $("pp-ss").textContent = `${pp.ss.toFixed(1)}pp · ${pp.stars.toFixed(2)}★`;

  drawPpGraph(pp);

  const list = $("pp-drops");
  list.replaceChildren();
  for (const drop of [...pp.drops].reverse().slice(0, 12)) {
    const item = element("li");
    item.append(
      element("span", "when", clock(drop.time)),
      element("span", "loss", `−${(drop.before - drop.after).toFixed(1)}pp`),
      element("span", "why", drop.reason),
      element("span", "detail", drop.detail),
    );
    list.append(item);
  }
}

function renderLive() {
  const live = state.live;
  if (!live) return;
  renderPp(live);
  const [label, tone] = LIVE_STATES[live.state] || LIVE_STATES.idle;
  $("live-state").textContent = label;
  $("live-state").className = `chip ${tone}`;

  const map = live.map;
  let line = "Start osu!stable to see hit errors while you play.";
  if (live.state === "unavailable") line = live.reason;
  else if (map) line = `${map.artist ? `${map.artist} – ` : ""}${map.title} [${map.difficulty}]`;
  else if (live.state !== "notRunning") line = "Pick a map and play to see hit errors.";
  $("live-map").textContent = line;

  const play = live.play;
  $("live-play").hidden = !play;
  if (!play) return;

  // The bar spans the 50 window. Zones are centred on 0.
  const [w300, w100, w50] = play.windows;
  const extent = w50 * 1.08;
  const percent = (ms) => 50 + (Math.max(-extent, Math.min(extent, ms)) / extent) * 50;
  for (const [name, width] of [["z50", w50], ["z100", w100], ["z300", w300]]) {
    const zone = document.querySelector(`.errorbar .${name}`);
    zone.style.left = `${percent(-width)}%`;
    zone.style.width = `${percent(width) - percent(-width)}%`;
  }
  const ticks = $("ticks");
  ticks.replaceChildren();
  const recent = play.recent;
  recent.forEach((error, index) => {
    const tick = element("div", "tick");
    const age = recent.length - 1 - index;
    tick.style.left = `${percent(error)}%`;
    tick.style.opacity = Math.max(0.12, 1 - age / 40).toFixed(2);
    tick.style.background = `var(--${error < 0 ? "early" : error > 0 ? "late" : "accent"})`;
    ticks.append(tick);
  });
  const lately = recent.slice(-30);
  $("mean-marker").hidden = !lately.length;
  if (lately.length) $("mean-marker").style.left = `${percent(lately.reduce((a, b) => a + b, 0) / lately.length)}%`;
  $("scale-early").textContent = `−${Math.round(w50)} ms early`;
  $("scale-late").textContent = `+${Math.round(w50)} ms late`;

  const stats = play.stats;
  $("t-ur").textContent = stats ? stats.unstableRate.toFixed(1) : "–";
  $("t-mean").textContent = stats ? `${signed(stats.mean)} ms` : "–";
  $("t-median").textContent = stats ? `${signed(stats.median)} ms` : "–";
  $("t-split").textContent = stats && play.hits ? `${Math.round((stats.early * 100) / play.hits)}% / ${Math.round((stats.late * 100) / play.hits)}%` : "–";
  $("t-combo").textContent = `${play.combo}× / ${play.maxCombo}×`;
  $("t-acc").textContent = `${play.accuracy.toFixed(2)}%`;

  const calibrated = state.calibration ? medianOf(state.calibration.medians || []) : null;
  const speed = play.rate !== 1 ? ` at ${play.rate}× speed` : "";
  $("live-compare").textContent = !stats
    ? "Hit errors appear as you hit circles."
    : calibrated === null
      ? `${play.hits} hits${speed}. Negative errors are early, positive are late.`
      : `${play.hits} hits${speed}. Your calibration songs have a ${signed(calibrated)} ms median; this play is ${signed(stats.median)} ms.`;
}

tauri.event.listen("live", (event) => {
  state.live = JSON.parse(event.payload);
  renderLive();
});

tauri.event.listen("watch", (event) => {
  state.watch = JSON.parse(event.payload);
  render();
});

tauri.event.listen("detected-play", (event) => {
  const message = JSON.parse(event.payload);
  if (message.ticks > state.latestDetection) {
    state.latestDetection = message.ticks;
    openDetected(message);
  }
});

tauri.event.listen("auto-apply-status", refreshCalibration);

// A running osu! client revealed its install folder.
tauri.event.listen("settings-changed", async () => {
  state.settings = JSON.parse(await invoke("settings"));
  render();
});

tauri.webview.getCurrentWebview().onDragDropEvent((event) => {
  const type = event.payload.type;
  document.body.classList.toggle("dropping", type === "enter" || type === "over");
  if (type === "drop") openPaths(event.payload.paths);
});

(async () => {
  state.settings = JSON.parse(await invoke("settings"));
  state.watch = JSON.parse(await invoke("watch_status"));
  state.live = JSON.parse(await invoke("live_status"));
  await refreshCalibration();
  render();
  openPaths(await invoke("launch_paths"));
})();
