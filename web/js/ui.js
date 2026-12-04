import { escapeHtml } from "./captions.js?v=20261204b";
import { playCutsceneSwell, playCutsceneCut, playElevatorDing } from "./audio_sfx.js?v=20261204b";

const DEMO_ICAOS = ["KSFO", "VHHX", "ESUP"];
let selectedFreeformIcao = "KSFO";
let lastCutsceneKind = "None";
let lastCutsceneShot = 0;

export function initLandingUi(engine, airportsCatalog, onLoadBrowserSave, onLoadCode) {
  renderLandingAirports(airportsCatalog);

  document.getElementById("btn-hero-play-demo")?.addEventListener("click", () => {
    const h = parseFloat(document.getElementById("freeform-time")?.value || "17.25");
    const w = document.getElementById("freeform-weather")?.value || "Clear";
    engine.start_freeform(selectedFreeformIcao, h, w);
  });

  document.getElementById("btn-hero-desktop")?.addEventListener("click", () => {
    document.getElementById("desktop-section")?.scrollIntoView({ behavior: "smooth", block: "start" });
  });

  document.getElementById("btn-peek-3d")?.addEventListener("click", () => {
    document.getElementById("apple-showcase-content")?.classList.add("hidden");
    document.getElementById("landing-peek-bar")?.classList.remove("hidden");
  });

  document.getElementById("btn-unpeek-3d")?.addEventListener("click", () => {
    document.getElementById("landing-peek-bar")?.classList.add("hidden");
    document.getElementById("apple-showcase-content")?.classList.remove("hidden");
  });

  document.getElementById("btn-start-freeform")?.addEventListener("click", () => {
    const h = parseFloat(document.getElementById("freeform-time")?.value || "17.25");
    const w = document.getElementById("freeform-weather")?.value || "Clear";
    engine.start_freeform(selectedFreeformIcao, h, w);
  });

  document.getElementById("btn-demo-keep-playing")?.addEventListener("click", () => {
    document.getElementById("demo-complete-modal")?.classList.add("hidden");
  });

  document.getElementById("btn-demo-back-showcase")?.addEventListener("click", () => {
    document.getElementById("demo-complete-modal")?.classList.add("hidden");
    engine.return_to_landing();
  });

  document.getElementById("btn-load-local")?.addEventListener("click", () => {
    onLoadBrowserSave();
  });

  document.getElementById("btn-import-landing-code")?.addEventListener("click", () => {
    const code = document.getElementById("landing-save-code")?.value || "";
    try {
      onLoadCode(code);
      document.getElementById("landing-load-msg").textContent = "";
    } catch (err) {
      document.getElementById("landing-load-msg").textContent = String(err);
    }
  });

  // Quick HUD interaction buttons
  document.querySelectorAll("[data-interact]").forEach((btn) => {
    btn.addEventListener("click", () => {
      engine.interact_by_id(btn.dataset.interact);
    });
  });

  document.getElementById("btn-hud-shoo")?.addEventListener("click", () => {
    engine.issue_command_json(JSON.stringify({ action: "ShooRunwayPark" }));
  });

  document.getElementById("btn-skip-cutscene")?.addEventListener("click", () => {
    engine.skip_cutscene();
  });

  document.getElementById("btn-hud-replay-intro")?.addEventListener("click", () => {
    engine.trigger_tower_entry_cutscene();
  });

  document.getElementById("menu-computer-btn")?.addEventListener("click", () => {
    const snap = JSON.parse(engine.get_snapshot_json());
    if (snap.mode !== "Landing") {
      if (snap.computer_open) engine.close_computer();
      else engine.open_computer();
    }
  });

  document.getElementById("menu-landing-btn")?.addEventListener("click", () => {
    engine.return_to_landing();
  });

  document.getElementById("btn-replay-ending")?.addEventListener("click", () => {
    document.getElementById("story-ending-modal")?.classList.add("hidden");
    engine.trigger_story_ending_cutscene();
  });

  document.getElementById("btn-continue-freeform")?.addEventListener("click", () => {
    document.getElementById("story-ending-modal")?.classList.add("hidden");
    engine.start_freeform("EDDI", 16.5, "Clear");
  });
}

function renderLandingAirports(airportsCatalog) {
  const grid = document.getElementById("landing-airport-grid");
  if (!grid) return;
  const filtered = DEMO_ICAOS
    .map((icao) => airportsCatalog.find((a) => a.icao === icao))
    .filter(Boolean);

  grid.innerHTML = filtered
    .map(
      (a) => `
      <div class="airport-card ${a.icao === selectedFreeformIcao ? "selected" : ""}" data-select-ap="${escapeHtml(a.icao)}">
        <div class="airport-card-top">
          <span>${escapeHtml(a.icao)} (${escapeHtml(a.iata)})</span>
          <span class="stars">${"★".repeat(a.difficulty)}</span>
        </div>
        <div style="font-weight:600; font-size:12.5px;">${escapeHtml(a.name)}</div>
        <div style="font-size:11.5px; color:#4b5563;">${escapeHtml(a.city)}, ${escapeHtml(a.country)} • ${a.runway_count} RWY</div>
        <div class="famous-badge">${escapeHtml(a.famous_for)}</div>
      </div>`
    )
    .join("");

  grid.querySelectorAll("[data-select-ap]").forEach((card) => {
    card.addEventListener("click", () => {
      selectedFreeformIcao = card.dataset.selectAp;
      renderLandingAirports(airportsCatalog);
    });
  });
}

export function renderHud(snap) {
  // Menu bar
  document.getElementById("mb-airport").textContent = snap.airport_icao;
  document.getElementById("mb-backend").textContent = snap.backend_name || "WebGPU";
  const mbAtis = document.getElementById("mb-atis");
  if (mbAtis) {
    mbAtis.textContent = `ATIS ${snap.atis_letter || "A"} • ${(snap.altimeter_inhg ?? 29.92).toFixed(2)}"`;
  }
  const mbSwear = document.getElementById("menu-swear-btn");
  if (mbSwear && typeof snap.swearing_enabled === "boolean") {
    mbSwear.textContent = snap.swearing_enabled ? "🤬 Swearing: ON" : "😇 Swearing: OFF";
  }
  document.getElementById("mb-weather").textContent = `${snap.weather} • ${snap.wind_speed_kts}kt`;
  document.getElementById("mb-clock").textContent = snap.time_str;

  const isLanding = snap.mode === "Landing";
  document.getElementById("landing-overlay")?.classList.toggle("hidden", !isLanding);
  document.getElementById("captions-container")?.classList.toggle("hidden", isLanding);
  document.getElementById("tower-hud")?.classList.toggle("hidden", isLanding || snap.computer_open || snap.cutscene !== "None");

  // Cutscene bars + shot telemetry + fade veil + synchronized sfx
  const inCutscene = !isLanding && snap.cutscene !== "None";
  document.getElementById("cutscene-bars")?.classList.toggle("hidden", !inCutscene);
  document.getElementById("captions-container")?.classList.toggle("in-cutscene", inCutscene);
  if (inCutscene) {
    const shotIdx = snap.cutscene_shot_idx || 1;
    if (lastCutsceneKind !== snap.cutscene) {
      playCutsceneSwell();
    } else if (shotIdx !== lastCutsceneShot) {
      if (snap.cutscene === "TowerEntry" && shotIdx === 3) {
        playElevatorDing();
      } else {
        playCutsceneCut();
      }
    }
    lastCutsceneKind = snap.cutscene;
    lastCutsceneShot = shotIdx;

    const veil = document.getElementById("cutscene-fade-veil");
    if (veil) veil.style.opacity = String((snap.cutscene_fade ?? 0).toFixed(3));
    const pill = document.getElementById("cutscene-shot-pill");
    if (pill) pill.textContent = snap.cutscene_shot_tag || `CAM 0${shotIdx}`;
    const lbl = document.getElementById("cutscene-label");
    if (lbl) lbl.textContent = snap.cutscene_title || "CINEMATIC SEQUENCE";
    const sub = document.getElementById("cutscene-subtitle");
    if (sub) sub.textContent = snap.cutscene_subtitle || "";
    const fill = document.getElementById("cutscene-progress-fill");
    if (fill) fill.style.width = `${Math.round((snap.cutscene_progress ?? 0) * 100)}%`;
  } else {
    lastCutsceneKind = "None";
    lastCutsceneShot = 0;
  }

  if (isLanding) return;

  document.getElementById("hud-airport-title").textContent = `${snap.airport_icao} — ${snap.airport_city}`;
  document.getElementById("hud-shift-badge").textContent = `${snap.shift_period} Shift`;
  document.getElementById("hud-tower-name").textContent = `${snap.current_tower_name} (${snap.rank})`;

  const storyLine = document.getElementById("hud-story-line");
  if (snap.mode === "Story" && snap.story_title) {
    storyLine.textContent = `${snap.story_title} — Movements: ${snap.shift_movements}/${snap.shift_target || 0}`;
  } else {
    storyLine.textContent = `Web Demo Shift — Movements: ${snap.shift_movements}/3`;
  }

  if (snap.shift_movements >= 3 && !window.__demoCompleteShown) {
    window.__demoCompleteShown = true;
    document.getElementById("demo-complete-modal")?.classList.remove("hidden");
  }

  document.getElementById("hud-xp").textContent = snap.xp;
  document.getElementById("hud-budget").textContent = `$${snap.budget}`;
  document.getElementById("hud-rep").textContent = `${Math.round(snap.reputation)}%`;

  const alertPct = Math.round(snap.alertness);
  document.getElementById("hud-alert-pct").textContent = `${alertPct}%`;
  document.getElementById("hud-alert-bar").style.width = `${alertPct}%`;

  const promptEl = document.getElementById("interact-prompt");
  if (snap.focused_prompt && !snap.computer_open) {
    promptEl.textContent = snap.focused_prompt;
    promptEl.classList.remove("hidden");
  } else {
    promptEl.classList.add("hidden");
  }

  const disEl = document.getElementById("hud-disaster-banner");
  if (snap.active_disaster) {
    disEl.textContent = `🚨 ${snap.active_disaster}`;
    disEl.classList.remove("hidden");
  } else {
    disEl.classList.add("hidden");
  }

  document.getElementById("btn-hud-shuttle")?.classList.toggle("hidden", !snap.has_shuttle);
  document.getElementById("btn-hud-shoo")?.classList.toggle("hidden", snap.airport_icao !== "EDDI");

  // Story Ending celebration popup (once when ending triggered)
  if (snap.story_ending_triggered && !window.__endingShown) {
    window.__endingShown = true;
    const modal = document.getElementById("story-ending-modal");
    modal?.classList.remove("hidden");
    document.getElementById("ending-stats").innerHTML = `
      <div>Total Landings: <strong>${snap.total_landings}</strong></div>
      <div>Total Takeoffs: <strong>${snap.total_takeoffs}</strong></div>
      <div>Emergencies Resolved: <strong>${snap.total_emergencies_handled}</strong></div>
      <div>Dropped Suitcases Rescued: <strong>${snap.total_bags_rescued}</strong></div>
      <div>Final Reputation: <strong>${Math.round(snap.reputation)}%</strong></div>
    `;
  }
}
