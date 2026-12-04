import { escapeHtml } from "./captions.js";

let selectedRegion = "ALL";
let selectedFreeformIcao = "KSFO";

export function initLandingUi(engine, airportsCatalog, onLoadBrowserSave, onLoadCode) {
  // Segmented tabs on Landing Page
  document.querySelectorAll("#landing-mode-tabs .seg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("#landing-mode-tabs .seg-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      document.querySelectorAll(".landing-tab").forEach((t) => t.classList.add("hidden"));
      document.getElementById(`tab-${btn.dataset.tab}`)?.classList.remove("hidden");
    });
  });

  // Region filter
  document.querySelectorAll("#region-filter .seg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("#region-filter .seg-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      selectedRegion = btn.dataset.region;
      renderLandingAirports(airportsCatalog);
    });
  });

  renderLandingAirports(airportsCatalog);

  document.getElementById("btn-start-story")?.addEventListener("click", () => {
    engine.start_story();
  });

  document.getElementById("btn-start-freeform")?.addEventListener("click", () => {
    const h = parseFloat(document.getElementById("freeform-time")?.value || "18.6");
    const w = document.getElementById("freeform-weather")?.value || "Clear";
    engine.start_freeform(selectedFreeformIcao, h, w);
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
  const filtered =
    selectedRegion === "ALL"
      ? airportsCatalog
      : airportsCatalog.filter((a) => a.region === selectedRegion);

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
  document.getElementById("mb-weather").textContent = `${snap.weather} • ${snap.wind_speed_kts}kt`;
  document.getElementById("mb-clock").textContent = snap.time_str;

  const isLanding = snap.mode === "Landing";
  document.getElementById("landing-overlay")?.classList.toggle("hidden", !isLanding);
  document.getElementById("tower-hud")?.classList.toggle("hidden", isLanding || snap.computer_open || snap.cutscene !== "None");

  // Cutscene bars
  const inCutscene = !isLanding && snap.cutscene !== "None";
  document.getElementById("cutscene-bars")?.classList.toggle("hidden", !inCutscene);
  if (inCutscene) {
    const labels = {
      TowerEntry: `ENTERING CONTROL TOWER — ${snap.airport_name.toUpperCase()}`,
      TowerShuttle: `AIRSIDE TOWER SHUTTLE TRANSFER — ${snap.airport_icao}`,
      StoryEnding: "CHIEF AIR TRAFFIC CONTROLLER — GRAND FINALE FLYOVER",
    };
    document.getElementById("cutscene-label").textContent = labels[snap.cutscene] || "CINEMATIC";
  }

  if (isLanding) return;

  document.getElementById("hud-airport-title").textContent = `${snap.airport_icao} — ${snap.airport_city}`;
  document.getElementById("hud-shift-badge").textContent = `${snap.shift_period} Shift`;
  document.getElementById("hud-tower-name").textContent = `${snap.current_tower_name} (${snap.rank})`;

  const storyLine = document.getElementById("hud-story-line");
  if (snap.mode === "Story" && snap.story_title) {
    storyLine.textContent = `${snap.story_title} — Movements: ${snap.shift_movements}/${snap.shift_target || 0}`;
  } else {
    storyLine.textContent = `Freeform Ops — Shift Movements: ${snap.shift_movements}`;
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
