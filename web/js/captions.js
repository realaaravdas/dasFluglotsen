export function renderCaptions(snap) {
  const container = document.getElementById("captions-container");
  if (!container) return;

  const active = snap.active_captions || [];
  container.innerHTML = active
    .map(
      (c) => `
      <div class="caption-line cat-${escapeHtml(c.category)}">
        <span class="caption-badge">${escapeHtml(c.badge)}</span>
        <span class="caption-speaker">${escapeHtml(c.speaker)}:</span>
        <span>${escapeHtml(c.text)}</span>
      </div>`
    )
    .join("");

  const histEl = document.getElementById("comms-history-list");
  if (histEl && snap.caption_history) {
    histEl.innerHTML = snap.caption_history
      .map(
        (c) => `
        <div class="hud-card" style="padding:7px 10px; display:flex; gap:8px; align-items:center;">
          <span class="menubar-pill">${escapeHtml(c.timestamp_str)}</span>
          <span class="menubar-pill">${escapeHtml(c.badge)}</span>
          <strong>${escapeHtml(c.speaker)}:</strong>
          <span>${escapeHtml(c.text)}</span>
        </div>`
      )
      .join("");
  }
}

export function escapeHtml(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}
