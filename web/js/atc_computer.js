import { escapeHtml } from "./captions.js";

let selectedAcId = null;
let currentApp = "radar";
let sweepAngle = 0;
let lastPanelStructureKey = "";
let lastFullStripsHtml = "";
let lastUpgradesHtml = "";
let lastTransferHtml = "";

export function initAtcComputer(engine, airportsCatalog, onSaveBrowser, onLoadCode) {
  const dockItems = document.querySelectorAll("#yosemite-dock .dock-item[data-app]");
  dockItems.forEach((btn) => {
    btn.addEventListener("click", () => {
      switchAtcApp(btn.dataset.app);
    });
  });

  document.getElementById("atc-close-btn")?.addEventListener("click", () => engine.close_computer());
  document.getElementById("atc-exit-btn")?.addEventListener("click", () => engine.close_computer());
  document.getElementById("dock-exit-btn")?.addEventListener("click", () => engine.close_computer());

  // Radar canvas click to select nearest blip
  const radarCanvas = document.getElementById("radar-canvas");
  radarCanvas?.addEventListener("click", (e) => {
    const snap = JSON.parse(engine.get_snapshot_json());
    const rect = radarCanvas.getBoundingClientRect();
    const cx = e.clientX - rect.left;
    const cy = e.clientY - rect.top;
    const w = rect.width;
    const h = rect.height;
    const scale = Math.min(w, h) / 7600;
    let bestId = null;
    let bestDist = 26;
    for (const ac of snap.aircraft || []) {
      const sx = w * 0.5 + ac.x * scale;
      const sy = h * 0.5 + ac.z * scale;
      const d = Math.hypot(cx - sx, cy - sy);
      if (d < bestDist) {
        bestDist = d;
        bestId = ac.id;
      }
    }
    if (bestId !== null) {
      selectedAcId = bestId;
      window.__selectedAcId = bestId;
      renderAtcComputer(engine, snap, airportsCatalog);
    }
  });

  // Weather & Time controls
  document.querySelectorAll("[data-weather]").forEach((b) => {
    b.addEventListener("click", () => engine.set_weather(b.dataset.weather));
  });
  document.getElementById("atis-time-slider")?.addEventListener("input", (e) => {
    engine.set_time_hour(parseFloat(e.target.value));
  });

  // Disaster triggers
  document.querySelectorAll("[data-disaster]").forEach((b) => {
    b.addEventListener("click", () => {
      try {
        engine.trigger_disaster(b.dataset.disaster);
      } catch (err) {
        console.warn(err);
      }
    });
  });

  // Save & Code buttons
  document.getElementById("btn-save-browser")?.addEventListener("click", () => {
    const code = onSaveBrowser();
    document.getElementById("atc-save-code").value = code;
    document.getElementById("atc-save-msg").textContent = "Saved to browser cache!";
  });
  document.getElementById("btn-gen-code")?.addEventListener("click", () => {
    const code = engine.export_save_code();
    document.getElementById("atc-save-code").value = code;
    document.getElementById("atc-save-msg").textContent = "Generated portable DFL1 save code.";
  });
  document.getElementById("btn-copy-code")?.addEventListener("click", async () => {
    const code = engine.export_save_code();
    document.getElementById("atc-save-code").value = code;
    try {
      await navigator.clipboard.writeText(code);
      document.getElementById("atc-save-msg").textContent = "Copied save code to clipboard!";
    } catch {
      document.getElementById("atc-save-msg").textContent = "Code ready in text box below.";
    }
  });
  document.getElementById("btn-import-atc-code")?.addEventListener("click", () => {
    const code = document.getElementById("atc-save-code").value;
    try {
      onLoadCode(code);
      document.getElementById("atc-save-msg").textContent = "Save imported!";
    } catch (err) {
      document.getElementById("atc-save-msg").textContent = String(err);
    }
  });
}

export function switchAtcApp(appName) {
  currentApp = appName;
  document.querySelectorAll(".atc-app").forEach((el) => el.classList.add("hidden"));
  document.getElementById(`app-${appName}`)?.classList.remove("hidden");
  document.querySelectorAll("#yosemite-dock .dock-item[data-app]").forEach((d) => {
    d.classList.toggle("active", d.dataset.app === appName);
  });
}

export function renderAtcComputer(engine, snap, airportsCatalog) {
  const desktop = document.getElementById("atc-desktop");
  if (!desktop) return;
  const zoom = snap.computer_zoom ?? (snap.computer_open ? 1.0 : 0.0);
  const shouldShow = (snap.computer_open || zoom > 0.35) && snap.mode !== "Landing";
  desktop.classList.toggle("hidden", !shouldShow);
  if (!shouldShow) return;

  const bezel = desktop.querySelector(".imac-bezel");
  if (bezel) {
    const t = Math.max(0, Math.min(1, (zoom - 0.35) / 0.65));
    const scale = 0.72 + 0.28 * t;
    bezel.style.transform = `scale(${scale.toFixed(3)})`;
    desktop.style.opacity = t.toFixed(3);
  }

  if (window.__selectedAcId !== undefined && window.__selectedAcId !== selectedAcId) {
    selectedAcId = window.__selectedAcId;
  }

  document.getElementById("atc-window-title").textContent =
    `STARS+ Workstation — ${snap.airport_icao} (${snap.airport_name}) • ${snap.current_tower_name}`;

  if (currentApp === "radar") {
    drawRadar(snap);
    renderSidebar(engine, snap);
  } else if (currentApp === "strips") {
    renderFlightStrips(engine, snap);
  } else if (currentApp === "atis") {
    document.getElementById("atis-summary").textContent =
      `${snap.airport_icao} ATIS Information ${snap.atis_letter || "A"}: Weather ${snap.weather}, Wind ${String(snap.wind_dir_deg).padStart(3, "0")}° at ${snap.wind_speed_kts} kt, Visibility ${snap.visibility_m}m, Altimeter ${(snap.altimeter_inhg ?? 29.92).toFixed(2)}" Hg.`;
    document.getElementById("atis-hour-lbl").textContent = snap.time_str;
  } else if (currentApp === "upgrades") {
    renderUpgradesAndTransfers(engine, snap, airportsCatalog);
  }
}

function drawRadar(snap) {
  const canvas = document.getElementById("radar-canvas");
  if (!canvas) return;
  const rect = canvas.getBoundingClientRect();
  if (rect.width < 10 || rect.height < 10) return;
  if (canvas.width !== Math.floor(rect.width) || canvas.height !== Math.floor(rect.height)) {
    canvas.width = Math.floor(rect.width);
    canvas.height = Math.floor(rect.height);
  }
  const ctx = canvas.getContext("2d");
  const w = canvas.width;
  const h = canvas.height;
  const cx = w * 0.5;
  const cy = h * 0.5;
  const scale = Math.min(w, h) / 7600;

  ctx.fillStyle = "#04140b";
  ctx.fillRect(0, 0, w, h);

  // Range rings
  ctx.strokeStyle = "rgba(45, 195, 105, 0.20)";
  ctx.lineWidth = 1;
  for (const rMeters of [1000, 2000, 3200]) {
    ctx.beginPath();
    ctx.arc(cx, cy, rMeters * scale, 0, Math.PI * 2);
    ctx.stroke();
  }

  // Sweeping beam
  sweepAngle = (sweepAngle + 0.03) % (Math.PI * 2);
  const grad = ctx.createRadialGradient(cx, cy, 4, cx, cy, Math.min(w, h) * 0.48);
  grad.addColorStop(0, "rgba(52, 245, 140, 0.25)");
  grad.addColorStop(1, "rgba(52, 245, 140, 0.0)");
  ctx.strokeStyle = "rgba(80, 255, 155, 0.55)";
  ctx.beginPath();
  ctx.moveTo(cx, cy);
  ctx.lineTo(cx + Math.cos(sweepAngle) * w * 0.5, cy + Math.sin(sweepAngle) * h * 0.5);
  ctx.stroke();

  // Runways
  for (const [_, name, hdgDeg, center, lenM] of snap.runways || []) {
    const rad = (hdgDeg * Math.PI) / 180;
    const dx = Math.sin(rad) * (lenM * 0.5);
    const dz = -Math.cos(rad) * (lenM * 0.5);
    const x1 = cx + (center[0] - dx) * scale;
    const y1 = cy + (center[1] - dz) * scale;
    const x2 = cx + (center[0] + dx) * scale;
    const y2 = cy + (center[1] + dz) * scale;
    ctx.strokeStyle = "#5eead4";
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();
    ctx.fillStyle = "#99f6e4";
    ctx.font = "10px monospace";
    ctx.fillText(name, x1 + 4, y1 - 4);
  }

  // Aircraft blips
  for (const ac of snap.aircraft || []) {
    const ax = cx + ac.x * scale;
    const ay = cy + ac.z * scale;
    const isSel = ac.id === selectedAcId;
    const isEmg = ac.emergency !== "None";

    ctx.fillStyle = isEmg ? "#ff453a" : isSel ? "#60a5fa" : ac.is_cargo ? "#c084fc" : "#4ade80";
    ctx.beginPath();
    ctx.arc(ax, ay, isSel ? 6 : 4.2, 0, Math.PI * 2);
    ctx.fill();

    if (isSel) {
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(ax, ay, 10, 0, Math.PI * 2);
      ctx.stroke();
    }

    // Velocity vector
    const hRad = (ac.heading_deg * Math.PI) / 180;
    ctx.strokeStyle = ctx.fillStyle;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.moveTo(ax, ay);
    ctx.lineTo(ax + Math.sin(hRad) * 14, ay - Math.cos(hRad) * 14);
    ctx.stroke();

    ctx.fillStyle = isEmg ? "#fca5a5" : "#bbf7d0";
    ctx.font = "10.5px monospace";
    const sqkStr = String(ac.squawk ?? 1200).padStart(4, "0");
    ctx.fillText(`${ac.callsign} ${ac.aircraft_type}`, ax + 8, ay - 3);
    ctx.fillText(`${ac.y_ft}ft ${ac.speed_kts}kt SQK ${sqkStr}`, ax + 8, ay + 9);
  }
}

function renderSidebar(engine, snap) {
  const list = snap.aircraft || [];
  if (!list.some((a) => a.id === selectedAcId) && list.length > 0) {
    selectedAcId = list[0].id;
  }
  const sel = list.find((a) => a.id === selectedAcId);
  const panel = document.getElementById("selected-ac-panel");
  if (sel && panel) {
    if (!panel.dataset.delegated) {
      panel.dataset.delegated = "1";
      panel.addEventListener("click", (e) => {
        const btn = e.target.closest("[data-cmd]");
        if (!btn) return;
        const rwIdx = parseInt(document.getElementById("cmd-rwy-select")?.value || "0", 10);
        const action = btn.dataset.cmd;
        const payload = { action, aircraft_id: selectedAcId, runway_idx: rwIdx };
        try {
          engine.issue_command_json(JSON.stringify(payload));
        } catch (err) {
          console.warn(err);
        }
      });
    }
    const structKey = `${sel.id}:${snap.airport_icao}:${(snap.runways || []).length}`;
    if (structKey !== lastPanelStructureKey) {
      lastPanelStructureKey = structKey;
      const rwOptions = (snap.runways || [])
        .map(([idx, name]) => `<option value="${idx}">RWY ${escapeHtml(name)}</option>`)
        .join("");
      panel.innerHTML = `
        <div style="display:flex; justify-content:space-between; align-items:center;">
          <strong id="sel-title">${escapeHtml(sel.radio_callsign)} (${escapeHtml(sel.aircraft_type)})</strong>
          <span class="menubar-pill" id="sel-phase">${escapeHtml(sel.phase)}</span>
        </div>
        <div id="sel-meta" style="font-size:11.5px; color:#4b5563; margin:3px 0 8px;"></div>
        <div style="display:flex; gap:6px; align-items:center; margin-bottom:6px;">
          <select id="cmd-rwy-select" class="aqua-select" style="padding:3px 6px; font-size:11.5px;">${rwOptions}</select>
          <button class="aqua-btn primary small" data-cmd="ClearLand">✓ Clear Land</button>
          <button class="aqua-btn success small" data-cmd="ClearTakeoff">🛫 Clear Takeoff</button>
        </div>
        <div style="display:flex; flex-wrap:wrap; gap:5px;">
          <button class="aqua-btn small" data-cmd="LineUpAndWait">Line Up &amp; Wait</button>
          <button class="aqua-btn small" data-cmd="HoldShort">Hold Short</button>
          <button class="aqua-btn small" data-cmd="TaxiToRunway">Taxi Runway</button>
          <button class="aqua-btn small" data-cmd="TaxiToGate">Taxi Gate</button>
          <button class="aqua-btn small" data-cmd="SendToDeIce">❄ De-Ice</button>
          <button class="aqua-btn small" data-cmd="GoAround">↺ Go Around</button>
          <button class="aqua-btn danger small" data-cmd="GrantEmergencyPriority">🚨 Priority</button>
          ${snap.airport_icao === "EDDI" ? '<button class="aqua-btn danger small" data-cmd="ShooRunwayPark">📣 Shoo Park</button>' : ""}
        </div>
      `;
    }
    const phaseEl = document.getElementById("sel-phase");
    const metaEl = document.getElementById("sel-meta");
    if (phaseEl) phaseEl.textContent = sel.phase;
    if (metaEl) {
      const sqkStr = String(sel.squawk ?? 1200).padStart(4, "0");
      metaEl.textContent = `${sel.airline_name} • SQK ${sqkStr} • Gate ${sel.gate_id} • TWY ${sel.current_taxiway} • ${sel.y_ft}ft / ${sel.speed_kts}kt`;
    }
  }

  const stripList = document.getElementById("radar-strip-list");
  if (stripList) {
    if (!stripList.dataset.delegated) {
      stripList.dataset.delegated = "1";
      stripList.addEventListener("click", (e) => {
        const el = e.target.closest("[data-acid]");
        if (!el) return;
        selectedAcId = parseInt(el.dataset.acid, 10);
        const latest = JSON.parse(engine.get_snapshot_json());
        renderAtcComputer(engine, latest, []);
      });
    }

    const activeIds = new Set(list.map((ac) => String(ac.id)));
    // Remove departed strips only
    for (const child of Array.from(stripList.children)) {
      if (!activeIds.has(child.dataset.acid)) {
        child.remove();
      }
    }
    // Update existing strip nodes in-place or append new ones
    for (const ac of list) {
      const idStr = String(ac.id);
      let row = stripList.querySelector(`.flight-strip[data-acid="${idStr}"]`);
      if (!row) {
        row = document.createElement("div");
        row.dataset.acid = idStr;
        row.innerHTML = `
          <div style="display:flex; justify-content:space-between; font-weight:700;">
            <span class="strip-cs"></span>
            <span class="strip-ph"></span>
          </div>
          <div class="strip-sub" style="font-size:11px; color:#475569;"></div>
        `;
        stripList.appendChild(row);
      }
      row.className = `flight-strip${ac.is_cargo ? " cargo" : ""}${ac.emergency !== "None" ? " emergency" : ""}${ac.id === selectedAcId ? " selected" : ""}`;
      row.querySelector(".strip-cs").textContent = `${ac.callsign} (${ac.aircraft_type})`;
      row.querySelector(".strip-ph").textContent = ac.phase;
      const sqkStr = String(ac.squawk ?? 1200).padStart(4, "0");
      row.querySelector(".strip-sub").textContent =
        `RWY ${ac.runway_name} • SQK ${sqkStr} • Gate ${ac.gate_id} • ${ac.y_ft}ft • ${ac.speed_kts}kt` +
        (ac.cleared_to_land ? " • 🟢 LND CLR" : "") +
        (ac.cleared_for_takeoff ? " • 🟢 TO CLR" : "");
    }
  }
}

function renderFlightStrips(engine, snap) {
  const grid = document.getElementById("full-strips-grid");
  if (!grid) return;
  if (!grid.dataset.delegated) {
    grid.dataset.delegated = "1";
    grid.addEventListener("click", (e) => {
      const el = e.target.closest("[data-jump-ac]");
      if (!el) return;
      selectedAcId = parseInt(el.dataset.jumpAc, 10);
      switchAtcApp("radar");
    });
  }
  const list = snap.aircraft || [];
  const arrivals = list.filter((a) => a.phase.includes("Approach") || a.phase === "LandingRollout" || a.phase === "GoAround");
  const ground = list.filter((a) => a.phase.includes("Taxi") || a.phase === "AtGateTurnaround" || a.phase === "Pushback" || a.phase === "DeIcing");
  const deps = list.filter((a) => a.phase === "HoldShort" || a.phase === "LineUpAndWait" || a.phase === "TakeoffRoll" || a.phase === "Climbout");

  const col = (title, items) => `
    <div class="hud-card">
      <strong>${title} (${items.length})</strong>
      <div class="strip-list" style="margin-top:8px;">
        ${items.map((ac) => `
          <div class="flight-strip ${ac.is_cargo ? "cargo" : ""}" data-jump-ac="${ac.id}">
            <strong>${escapeHtml(ac.radio_callsign)}</strong> — ${escapeHtml(ac.phase)}<br/>
            <span style="font-size:11px; color:#555;">RWY ${escapeHtml(ac.runway_name)} | SQK ${String(ac.squawk ?? 1200).padStart(4, "0")} | ${ac.y_ft}ft | ${ac.speed_kts}kt</span>
          </div>`).join("") || '<span style="color:#64748b;">None</span>'}
      </div>
    </div>`;

  const html = col("Arrivals", arrivals) + col("Apron & Taxiways", ground) + col("Departures", deps);
  if (html !== lastFullStripsHtml) {
    lastFullStripsHtml = html;
    grid.innerHTML = html;
  }
}

function renderUpgradesAndTransfers(engine, snap, airportsCatalog) {
  document.getElementById("upg-budget").textContent = `$${snap.budget}`;
  const upgEl = document.getElementById("upgrades-list");
  const upgrades = JSON.parse(engine.get_upgrades_catalog_json());
  if (upgEl) {
    if (!upgEl.dataset.delegated) {
      upgEl.dataset.delegated = "1";
      upgEl.addEventListener("click", (e) => {
        const b = e.target.closest("[data-buy-upg]");
        if (!b) return;
        try {
          engine.buy_upgrade(b.dataset.buyUpg);
        } catch (err) {
          alert(String(err));
        }
      });
    }
    const html = upgrades
      .map((u) => {
        const maxed = u.next_cost === null;
        return `
        <div class="hud-card" style="display:flex; flex-direction:column; gap:4px;">
          <div style="display:flex; justify-content:space-between;">
            <strong>${escapeHtml(u.name)}</strong>
            <span class="menubar-pill">Lv ${u.current_level}/${u.max_level}</span>
          </div>
          <span style="font-size:11.5px; color:#4b5563;">${escapeHtml(u.description)}</span>
          <button class="aqua-btn primary small" data-buy-upg="${escapeHtml(u.id)}" ${maxed ? "disabled" : ""}>
            ${maxed ? "Maxed Out" : `Upgrade ($${u.next_cost})`}
          </button>
        </div>`;
      })
      .join("");
    if (html !== lastUpgradesHtml) {
      lastUpgradesHtml = html;
      upgEl.innerHTML = html;
    }
  }

  const unlocked = new Set(snap.unlocked_airports || []);
  const grid = document.getElementById("transfer-airport-grid");
  if (grid) {
    if (!grid.dataset.delegated) {
      grid.dataset.delegated = "1";
      grid.addEventListener("click", (e) => {
        const b = e.target.closest("[data-transfer]");
        if (!b) return;
        try {
          engine.transfer_airport(b.dataset.transfer);
        } catch (err) {
          alert(String(err));
        }
      });
    }
    const html = airportsCatalog
      .map((a) => {
        const isCurrent = a.icao === snap.airport_icao;
        const isUnlocked = unlocked.has(a.icao);
        const label = isCurrent ? "Active Airport" : isUnlocked ? "Transfer Here" : `Unlock & Fly ($${a.unlock_cost})`;
        return `
        <div class="airport-card ${isCurrent ? "selected" : ""}">
          <div class="airport-card-top">
            <span>${escapeHtml(a.icao)} — ${escapeHtml(a.city)}</span>
            <span class="stars">${"★".repeat(a.difficulty)}</span>
          </div>
          <span style="font-size:11.5px; color:#4b5563;">${escapeHtml(a.country)} • ${a.runway_count} RWY • ${a.tower_count} Tower(s)</span>
          <div class="famous-badge">${escapeHtml(a.famous_for)}</div>
          <button class="aqua-btn ${isCurrent ? "" : "primary"} small" data-transfer="${escapeHtml(a.icao)}" ${isCurrent ? "disabled" : ""}>${label}</button>
        </div>`;
      })
      .join("");
    if (html !== lastTransferHtml) {
      lastTransferHtml = html;
      grid.innerHTML = html;
    }
  }
}
