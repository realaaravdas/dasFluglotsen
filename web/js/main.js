import init, { DasFluglotsenEngine } from "../pkg/das_fluglotsen.js?v=20261204d";
import { unlockAudio, toggleMute } from "./audio_sfx.js?v=20261204d";
import { initAtcComputer, renderAtcComputer } from "./atc_computer.js?v=20261204d";
import { renderCaptions } from "./captions.js?v=20261204d";
import { initLandingUi, renderHud } from "./ui.js?v=20261204d";

const SAVE_STORAGE_KEY = "dasFluglotsen_autosave_v1";

async function bootstrap() {
  const canvas = document.getElementById("gpu-canvas");
  const setCanvasSize = () => {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, Math.floor(window.innerWidth * dpr));
    const h = Math.max(1, Math.floor(window.innerHeight * dpr));
    canvas.width = w;
    canvas.height = h;
    return [w, h];
  };
  setCanvasSize();

  await init();
  const engine = await DasFluglotsenEngine.create("gpu-canvas");

  window.addEventListener("resize", () => {
    const [w, h] = setCanvasSize();
    engine.resize(w, h);
  });

  const airportsCatalog = JSON.parse(engine.get_airports_catalog_json());

  const saveToBrowser = () => {
    const code = engine.export_save_code();
    try {
      localStorage.setItem(SAVE_STORAGE_KEY, code);
    } catch {
      // ignore storage quota errors
    }
    return code;
  };

  const loadCode = (code) => {
    engine.import_save_code(code);
    saveToBrowser();
  };

  const loadFromBrowser = () => {
    const saved = localStorage.getItem(SAVE_STORAGE_KEY);
    if (!saved) {
      document.getElementById("landing-load-msg").textContent = "No browser autosave found yet.";
      return;
    }
    loadCode(saved);
  };

  const existingSave = localStorage.getItem(SAVE_STORAGE_KEY);
  const localStatus = document.getElementById("local-save-status");
  if (localStatus) {
    localStatus.textContent = existingSave
      ? "Autosave found in browser cache — click Resume to continue your career!"
      : "No autosave in browser cache yet. Start a shift to auto-save.";
  }

  initLandingUi(engine, airportsCatalog, loadFromBrowser, loadCode);
  initAtcComputer(engine, airportsCatalog, saveToBrowser, loadCode);

  window.addEventListener("pointerdown", unlockAudio, { passive: true });
  window.addEventListener("keydown", unlockAudio, { passive: true });
  const sfxBtn = document.getElementById("menu-sfx-btn");
  sfxBtn?.addEventListener("click", () => {
    unlockAudio();
    const muted = toggleMute();
    sfxBtn.textContent = muted ? "🔇 Muted" : "🔊 SFX";
  });
  const swearBtn = document.getElementById("menu-swear-btn");
  swearBtn?.addEventListener("click", () => {
    unlockAudio();
    const on = engine.toggle_swearing();
    swearBtn.textContent = on ? "🤬 Swearing: ON" : "😇 Swearing: OFF";
  });

  // Input state
  const keys = new Set();
  let dragging = false;
  let lastMouseX = 0;
  let lastMouseY = 0;
  let pendingYaw = 0;
  let pendingPitch = 0;

  window.addEventListener("keydown", (e) => {
    if (e.target && (e.target.tagName === "TEXTAREA" || e.target.tagName === "INPUT" || e.target.tagName === "SELECT")) {
      return;
    }
    keys.add(e.code);
    if (e.code === "Space") {
      const snap = JSON.parse(engine.get_snapshot_json());
      if (snap.mode !== "Landing" && snap.cutscene !== "None") {
        e.preventDefault();
        engine.skip_cutscene();
        return;
      }
    } else if (e.code === "KeyE") {
      engine.interact();
    } else if (e.code === "Tab") {
      e.preventDefault();
      const snap = JSON.parse(engine.get_snapshot_json());
      if (snap.mode !== "Landing") {
        if (snap.computer_open) engine.close_computer();
        else engine.open_computer();
      }
    } else if (e.code === "Escape") {
      const snap = JSON.parse(engine.get_snapshot_json());
      if (snap.mode !== "Landing" && snap.cutscene !== "None") {
        engine.skip_cutscene();
      } else {
        engine.close_computer();
      }
    } else if (e.code === "Digit1" || e.code === "Digit2") {
      const idx = e.code === "Digit1" ? 0 : 1;
      const bar = document.getElementById("world-atc-bar");
      if (bar && !bar.classList.contains("hidden")) {
        const btns = bar.querySelectorAll("[data-wcmd]");
        if (btns[idx]) btns[idx].click();
      }
    }
  });

  window.addEventListener("keyup", (e) => {
    keys.delete(e.code);
  });

  canvas.addEventListener("mousedown", (e) => {
    dragging = true;
    lastMouseX = e.clientX;
    lastMouseY = e.clientY;
  });
  window.addEventListener("mouseup", () => {
    dragging = false;
  });
  window.addEventListener("mousemove", (e) => {
    if (document.pointerLockElement === canvas) {
      pendingYaw += e.movementX * 0.14;
      pendingPitch -= e.movementY * 0.14;
    } else if (dragging) {
      const dx = e.clientX - lastMouseX;
      const dy = e.clientY - lastMouseY;
      lastMouseX = e.clientX;
      lastMouseY = e.clientY;
      pendingYaw += dx * 0.18;
      pendingPitch -= dy * 0.18;
    }
  });

  let lastTime = performance.now();
  let uiAccum = 0;
  let saveAccum = 0;

  function frame(now) {
    const dt = Math.min((now - lastTime) / 1000, 0.1);
    lastTime = now;

    let fwd = 0;
    let right = 0;
    if (keys.has("KeyW") || keys.has("ArrowUp")) fwd += 1;
    if (keys.has("KeyS") || keys.has("ArrowDown")) fwd -= 1;
    if (keys.has("KeyD") || keys.has("ArrowRight")) right += 1;
    if (keys.has("KeyA") || keys.has("ArrowLeft")) right -= 1;

    engine.move_input(fwd, right, pendingYaw, pendingPitch, dt);
    pendingYaw = 0;
    pendingPitch = 0;

    engine.tick(dt);
    engine.render();

    uiAccum += dt;
    saveAccum += dt;
    if (uiAccum >= 0.1) {
      uiAccum = 0;
      const snap = JSON.parse(engine.get_snapshot_json());
      renderHud(snap, engine);
      renderCaptions(snap);
      renderAtcComputer(engine, snap, airportsCatalog);

      if (saveAccum >= 6.0 && snap.mode !== "Landing") {
        saveAccum = 0;
        saveToBrowser();
      }
    }

    requestAnimationFrame(frame);
  }

  requestAnimationFrame(frame);
}

bootstrap().catch((err) => {
  console.error("Failed to start dasFluglotsen:", err);
  const badge = document.getElementById("mb-backend");
  if (badge) {
    badge.textContent = "GPU Error";
    badge.style.background = "#fee2e2";
    badge.style.color = "#991b1b";
  }
});
