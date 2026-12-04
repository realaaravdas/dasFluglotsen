import { playChatSfx } from "./audio_sfx.js";

let lastCapKey = "";
let lastHistKey = "";
const seenCaptionIds = new Set();
const seenInterruptedIds = new Set();

export function renderCaptions(snap) {
  const container = document.getElementById("captions-container");
  if (!container) return;

  const active = snap.active_captions || [];
  const capKey = active.map((c) => `${c.id}:${c.interrupted ? 1 : 0}`).join(",");
  if (capKey !== lastCapKey) {
    lastCapKey = capKey;
    for (const c of active) {
      if (!seenCaptionIds.has(c.id)) {
        seenCaptionIds.add(c.id);
        const kind = c.sfx_kind || (c.category === "Emergency" ? "emergency" : c.channel === "RADIO" ? "radio" : "local");
        playChatSfx(kind);
      } else if (c.interrupted && !seenInterruptedIds.has(c.id)) {
        seenInterruptedIds.add(c.id);
        playChatSfx("stepped_on");
      }
    }
    if (seenCaptionIds.size > 200) {
      seenCaptionIds.clear();
      seenInterruptedIds.clear();
      for (const c of active) {
        seenCaptionIds.add(c.id);
        if (c.interrupted) seenInterruptedIds.add(c.id);
      }
    }
    container.innerHTML = active
      .map(
        (c) => {
          const ch = c.channel === "RADIO" ? "RADIO" : "LOCAL";
          const chIcon = ch === "RADIO" ? "📻 RADIO" : "🗣 LOCAL";
          const cls = `caption-line cat-${escapeHtml(c.category)}${c.interrupted ? " interrupted" : ""}`;
          return `
        <div class="${cls}">
          <span class="channel-pill ch-${ch}">${chIcon}</span>
          <span class="caption-badge">${escapeHtml(c.badge)}</span>
          <span class="caption-speaker">${escapeHtml(c.speaker)}:</span>
          <span>${escapeHtml(c.text)}</span>
        </div>`;
        }
      )
      .join("");
  }

  const histEl = document.getElementById("comms-history-list");
  if (histEl && snap.caption_history) {
    const hKey = `${snap.caption_history.length}:${snap.caption_history[0]?.id ?? 0}`;
    if (hKey !== lastHistKey) {
      lastHistKey = hKey;
      histEl.innerHTML = snap.caption_history
        .map(
          (c) => {
            const ch = c.channel === "RADIO" ? "RADIO" : "LOCAL";
            return `
          <div class="hud-card" style="padding:7px 10px; display:flex; gap:8px; align-items:center;">
            <span class="menubar-pill">${escapeHtml(c.timestamp_str)}</span>
            <span class="channel-pill ch-${ch}">${ch}</span>
            <span class="menubar-pill">${escapeHtml(c.badge)}</span>
            <strong>${escapeHtml(c.speaker)}:</strong>
            <span>${escapeHtml(c.text)}</span>
          </div>`;
          }
        )
        .join("");
    }
  }
}

export function escapeHtml(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}
