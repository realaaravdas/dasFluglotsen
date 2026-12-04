let lastCapKey = "";
let lastHistKey = "";

export function renderCaptions(snap) {
  const container = document.getElementById("captions-container");
  if (!container) return;

  const active = snap.active_captions || [];
  const capKey = active.map((c) => c.id).join(",");
  if (capKey !== lastCapKey) {
    lastCapKey = capKey;
    container.innerHTML = active
      .map(
        (c) => {
          const ch = c.channel === "RADIO" ? "RADIO" : "LOCAL";
          const chIcon = ch === "RADIO" ? "📻 RADIO" : "🗣 LOCAL";
          return `
        <div class="caption-line cat-${escapeHtml(c.category)}">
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
