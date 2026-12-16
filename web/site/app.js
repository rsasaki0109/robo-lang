"use strict";
(async () => {
  const $ = id => document.getElementById(id);
  const EXAMPLES = [
    ["square.robo", "四角形"],
    ["spiral.robo", "らせん"],
    ["patrol.robo", "往復パトロール"],
    ["adaptive.robo", "速度の切り替え"],
    ["functions.robo", "関数"],
    ["units.robo", "物理単位"],
    ["sensors.robo", "センサーで壁に接近", "2 -1 2.1 1"],
    ["visualization.robo", "壁を迂回", "2 -1 2.1 1"],
    ["route.robo", "経路データ"],
    ["states.robo", "状態機械", "2 -1 2.1 1"],
    ["strings.robo", "文字列ログ"],
    ["tasks.robo", "タスク列", "1 -1 1.1 1"],
    ["history.robo", "センサー履歴", "1 -1 1.1 1"],
    ["generics.robo", "ジェネリクス"],
    ["match_values.robo", "match式"],
    ["if_values.robo", "if式"],
    ["stdlib.robo", "標準ライブラリ"],
    ["modules/main.robo", "モジュール"],
  ];
  const source = $("source"), gutter = $("gutter"), consoleEl = $("console");
  const select = $("example");
  let currentName = "examples/playground.robo";

  for (const [file, label] of EXAMPLES) {
    const option = document.createElement("option");
    option.value = file; option.textContent = `${label} (${file})`;
    select.appendChild(option);
  }
  const custom = document.createElement("option");
  custom.value = ""; custom.textContent = "（共有されたコード）"; custom.hidden = true;
  select.appendChild(custom);

  function updateGutter() {
    const lines = source.value.split("\n").length;
    let text = "";
    for (let i = 1; i <= lines; i++) text += i + "\n";
    gutter.textContent = text;
    source.style.height = "auto";
    source.style.height = source.scrollHeight + "px";
  }
  source.addEventListener("input", updateGutter);
  source.addEventListener("keydown", event => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) { event.preventDefault(); run(false); return; }
    if (event.key === "Tab" && !event.shiftKey) {
      event.preventDefault();
      document.execCommand("insertText", false, "    ");
    }
  });

  async function loadExample(file) {
    const entry = EXAMPLES.find(e => e[0] === file) || EXAMPLES[0];
    const response = await fetch(`examples/${entry[0]}`);
    source.value = response.ok ? await response.text() : `// ${entry[0]} を読み込めませんでした`;
    $("obstacles").value = entry[2] || "";
    currentName = `examples/${entry[0]}`;
    select.value = entry[0];
    updateGutter();
  }
  select.addEventListener("change", async () => { await loadExample(select.value); history.replaceState(null, "", location.pathname); run(false); });

  // Share: encode code and world settings in the URL hash.
  const encode = text => btoa(String.fromCharCode(...new TextEncoder().encode(text))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  const decode = text => new TextDecoder().decode(Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0)));
  $("share").addEventListener("click", async () => {
    const params = new URLSearchParams({ code: encode(source.value) });
    if ($("obstacles").value.trim()) params.set("obstacles", $("obstacles").value.trim());
    if ($("sensor-range").value !== "10") params.set("range", $("sensor-range").value);
    const url = `${location.origin}${location.pathname}#${params}`;
    history.replaceState(null, "", url);
    try { await navigator.clipboard.writeText(url); $("share").textContent = "コピーしました"; }
    catch { $("share").textContent = "URLを更新しました"; }
    setTimeout(() => { $("share").textContent = "共有"; }, 1800);
  });

  // WebAssembly interpreter.
  const { instance } = await WebAssembly.instantiateStreaming(fetch("robo.wasm"), {});
  const wasm = instance.exports;
  const encoder = new TextEncoder(), decoder = new TextDecoder();
  function put(bytes) {
    const pointer = wasm.robo_alloc(bytes.length);
    new Uint8Array(wasm.memory.buffer, pointer, bytes.length).set(bytes);
    return [pointer, bytes.length];
  }
  const read = (pointer, length) => decoder.decode(new Uint8Array(wasm.memory.buffer, pointer, length));

  function parseObstacles(text) {
    const result = [];
    for (const part of text.split(/[;\n]/)) {
      if (!part.trim()) continue;
      const values = part.trim().split(/[\s,]+/).map(Number);
      if (values.length !== 4 || values.some(v => !Number.isFinite(v))) throw new Error(`障害物の指定が不正です: "${part.trim()}"（4つの数値が必要です）`);
      result.push(...values);
    }
    return result;
  }

  function run(check) {
    let obstacles;
    try { obstacles = parseObstacles($("obstacles").value); }
    catch (error) { show(error.message, "error"); return; }
    const range = Number($("sensor-range").value);
    const steps = Math.floor(Number($("max-steps").value));
    if (!(steps >= 1 && steps <= 10_000_000)) { show("最大ステップ数は1〜10000000で指定してください", "error"); return; }
    const [namePointer, nameLength] = put(encoder.encode(currentName));
    const [codePointer, codeLength] = put(encoder.encode(source.value));
    const bytes = new Uint8Array(new Float64Array(obstacles).buffer);
    const [obstaclePointer, obstacleLength] = put(bytes);
    let status;
    try {
      status = wasm.robo_run(namePointer, nameLength, codePointer, codeLength, obstaclePointer, obstacles.length / 4, range, steps, check ? 1 : 0);
    } catch (error) {
      show(`内部エラー: ${error}`, "error");
      return;
    } finally {
      wasm.robo_free(namePointer, nameLength); wasm.robo_free(codePointer, codeLength); wasm.robo_free(obstaclePointer, obstacleLength);
    }
    const text = read(wasm.robo_text_ptr(), wasm.robo_text_len());
    show(text, status === 0 ? "ok" : "error");
    if (status === 0 && !check) {
      const html = read(wasm.robo_html_ptr(), wasm.robo_html_len());
      $("viewer").srcdoc = html;
      $("viewer").hidden = false;
      $("placeholder").hidden = true;
    }
  }
  function show(text, kind) { consoleEl.textContent = text || "（出力なし）"; consoleEl.className = kind; }
  $("run").addEventListener("click", () => run(false));
  $("check").addEventListener("click", () => run(true));

  // Initial program: shared code in the hash, or the first example.
  const params = new URLSearchParams(location.hash.slice(1));
  if (params.has("code")) {
    try {
      source.value = decode(params.get("code"));
      $("obstacles").value = params.get("obstacles") || "";
      if (params.has("range")) $("sensor-range").value = params.get("range");
      select.value = ""; updateGutter();
    } catch { await loadExample(EXAMPLES[0][0]); }
  } else {
    await loadExample(EXAMPLES[0][0]);
  }
  $("run").disabled = false; $("run").textContent = "実行";
  run(false);
})().catch(error => {
  const el = document.getElementById("console");
  el.textContent = `プレイグラウンドを起動できませんでした: ${error}`;
  el.className = "error";
});
