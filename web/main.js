// The page's half of the web version: input, sound, network and showing the picture. The game
// itself is tylerdoom.wasm (../crates/web, which documents the functions used here).

const SETTINGS_KEY = "doomish-settings"; // the same as the original web version's
const SAMPLE_RATE = 22050;

const canvas = document.getElementById("screen");
const message = document.getElementById("message");
const fail = (text) => { message.textContent = text; };

let game; // the wasm module's functions

// --- strings in and out of wasm memory ---

const bytes = (ptr, len) => new Uint8Array(game.memory.buffer, ptr, len);
const readString = (ptr, len) => new TextDecoder().decode(bytes(ptr, len));
function passString(s) {
  const data = new TextEncoder().encode(s);
  const ptr = game.alloc(data.length);
  bytes(ptr, data.length).set(data);
  return [ptr, data.length];
}

// --- sound ---

let audio = null; // browsers only allow sound after a click or key press
let buffers = [];
const voices = new Map(); // id -> {source, gain}

function startAudio() {
  if (audio) {
    if (audio.state === "suspended") audio.resume();
    return;
  }
  audio = new AudioContext({ latencyHint: "interactive" });
  buffers = Array.from({ length: game.sound_count() }, (_, i) => {
    const samples = new Int16Array(game.memory.buffer, game.sound_ptr(i), game.sound_len(i));
    const buffer = audio.createBuffer(1, samples.length, SAMPLE_RATE);
    buffer.getChannelData(0).set(Float32Array.from(samples, (v) => v / 32768));
    return buffer;
  });
}

function play(sound, voice) {
  if (!audio || audio.state !== "running" || voices.size >= 16) return;
  const source = audio.createBufferSource();
  const gain = audio.createGain();
  source.buffer = buffers[sound];
  source.connect(gain).connect(audio.destination);
  source.onended = () => voices.delete(voice);
  source.start();
  voices.set(voice, { source, gain });
}

function fadeOut(voice) {
  const v = voices.get(voice);
  if (!v) return;
  v.gain.gain.setValueAtTime(1, audio.currentTime);
  v.gain.gain.linearRampToValueAtTime(0, audio.currentTime + 0.08);
  v.source.stop(audio.currentTime + 0.08);
}

// --- mouse capture and fullscreen ---

let wantMouse = false;
let mouseLostAt = -1e9;

function grabMouse(on) {
  wantMouse = on;
  if (!on) {
    document.exitPointerLock();
  } else if (document.pointerLockElement !== canvas) {
    // Refused without a recent click or key press, or right after Esc: the next click tries again.
    canvas.requestPointerLock()?.catch?.(() => {});
  }
}

document.addEventListener("pointerlockchange", () => {
  if (!document.pointerLockElement && wantMouse) { // the player pressed Esc: pause
    wantMouse = false;
    mouseLostAt = performance.now();
    game.focus_lost();
  }
});

async function setFullscreen(on) {
  try {
    if (on) {
      await document.documentElement.requestFullscreen();
      await navigator.keyboard?.lock?.(); // lets Ctrl+W and Esc reach the game (where supported)
    } else if (document.fullscreenElement) {
      await document.exitFullscreen();
    }
  } catch (e) {
    console.warn("fullscreen:", e);
    game.fullscreen_changed(!!document.fullscreenElement);
  }
}
document.addEventListener("fullscreenchange", () => game.fullscreen_changed(!!document.fullscreenElement));

// --- network (the leaderboard) ---

async function http(id, head, body) {
  const [method, url, ...headerLines] = head.split("\n");
  const headers = headerLines.map((line) => {
    const i = line.indexOf(": ");
    return [line.slice(0, i), line.slice(i + 2)];
  });
  let status = 0, text = "";
  try {
    const reply = await fetch(url, { method, headers, body: body || undefined, signal: AbortSignal.timeout(8000) });
    text = await reply.text();
    status = reply.status;
  } catch { /* offline, blocked, timed out: status 0 */ }
  game.http_done(id, status, ...passString(text));
}

// --- keyboard and mouse ---

function addInput() {
  addEventListener("keydown", (e) => {
    startAudio();
    if (e.code === "Escape" && performance.now() - mouseLostAt < 300) return; // already paused by this press
    const used = game.key(...passString(e.code), true, e.repeat);
    if (e.key.length === 1 && !e.repeat && !e.ctrlKey && !e.metaKey && !e.altKey) game.text(...passString(e.key));
    if (used) e.preventDefault(); // no scrolling, tabbing away, Ctrl+S...
  });
  addEventListener("keyup", (e) => game.key(...passString(e.code), false, false));
  addEventListener("mousemove", (e) => {
    if (document.pointerLockElement) {
      game.mouse_delta(e.movementX, e.movementY);
    } else {
      game.mouse_pos(e.clientX * canvas.width / innerWidth, e.clientY * canvas.height / innerHeight);
    }
  });
  addEventListener("mousedown", (e) => {
    startAudio();
    e.preventDefault();
    canvas.focus();
    game.mouse_button(e.button, true);
  });
  addEventListener("mouseup", (e) => game.mouse_button(e.button, false));
  addEventListener("contextmenu", (e) => e.preventDefault());
  addEventListener("wheel", (e) => {
    e.preventDefault();
    const perNotch = [100, 3, 1][e.deltaMode]; // pixels, lines, pages
    game.wheel(-Math.max(-1, Math.min(1, e.deltaY / perNotch)));
  }, { passive: false });
  addEventListener("blur", () => game.focus_lost());
  // Ctrl (slide) + W (forward) closes the tab in most browsers: ask first.
  addEventListener("beforeunload", (e) => { if (game.in_round()) e.preventDefault(); });
}

// --- picture ---

function makeScreen() {
  const gl = canvas.getContext("webgl", { alpha: false, antialias: false, depth: false });
  if (!gl) throw new Error("this browser has no WebGL");
  const program = gl.createProgram();
  const shader = (type, source) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, source);
    gl.compileShader(s);
    gl.attachShader(program, s);
  };
  shader(gl.VERTEX_SHADER, `attribute vec2 p; varying vec2 uv;
    void main() { uv = vec2(p.x, 1.0 - p.y); gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0); }`);
  shader(gl.FRAGMENT_SHADER, `precision highp float; varying vec2 uv; uniform sampler2D t;
    void main() { gl_FragColor = vec4(texture2D(t, uv).bgr, 1.0); }`);
  gl.linkProgram(program);
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 2, 0, 0, 2]), gl.STATIC_DRAW); // one big triangle
  gl.enableVertexAttribArray(0);
  gl.bindAttribLocation(program, 0, "p");
  gl.vertexAttribPointer(gl.getAttribLocation(program, "p"), 2, gl.FLOAT, false, 0, 0);
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  for (const [name, value] of [["MIN_FILTER", "NEAREST"], ["MAG_FILTER", "NEAREST"], ["WRAP_S", "CLAMP_TO_EDGE"], ["WRAP_T", "CLAMP_TO_EDGE"]]) {
    gl.texParameteri(gl.TEXTURE_2D, gl["TEXTURE_" + name], gl[value]);
  }
  let size = "";
  return (ptr, w, h) => {
    const pixels = bytes(ptr, w * h * 4);
    if (size !== `${w}x${h}`) {
      size = `${w}x${h}`;
      gl.viewport(0, 0, w, h);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
}

/// The page's size in real pixels.
const pageSize = () => [innerWidth, innerHeight].map((v) => Math.max(1, Math.round(v * (devicePixelRatio || 1))));

// --- start ---

async function main() {
  const page = {
    log_error: (ptr, len) => {
      console.error(readString(ptr, len));
      fail("The game crashed. Reload the page to start again.");
    },
    play,
    fade_out: fadeOut,
    grab_mouse: (on) => grabMouse(!!on),
    set_fullscreen: (on) => setFullscreen(!!on),
    save_settings: (ptr, len) => {
      try { localStorage.setItem(SETTINGS_KEY, readString(ptr, len)); } catch { /* storage blocked */ }
    },
    http: (id, head, headLen, body, bodyLen) => http(id, readString(head, headLen), readString(body, bodyLen)),
  };
  const wasm = await fetch("tylerdoom.wasm");
  if (!wasm.ok) throw new Error(`tylerdoom.wasm: HTTP ${wasm.status}`);
  game = (await WebAssembly.instantiate(await wasm.arrayBuffer(), { page })).instance.exports;

  const show = makeScreen();
  let saved = "";
  try { saved = localStorage.getItem(SETTINGS_KEY) || ""; } catch { /* storage blocked */ }
  [canvas.width, canvas.height] = pageSize();
  game.init(...passString(saved), canvas.width, canvas.height, crypto.getRandomValues(new Uint32Array(1))[0]);
  addInput();
  canvas.focus();
  message.textContent = "";

  let last = performance.now();
  const tick = (now) => {
    const [w, h] = pageSize();
    if (w !== canvas.width || h !== canvas.height) {
      [canvas.width, canvas.height] = [w, h];
      game.resize(w, h);
    }
    const d = new Date();
    game.set_clock(d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes(), (d.getDay() + 6) % 7);
    show(game.frame(Math.max(0, now - last) / 1000), w, h);
    last = now;
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

main().catch((e) => {
  console.error(e);
  fail(`Couldn't start the game: ${e.message}`);
});
