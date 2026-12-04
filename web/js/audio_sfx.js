// Procedural Web Audio API synthesizer inspired by Barotrauma's lo-fi headset radio
// clicks, transceiving squelch bursts, carrier-clash heterodynes, and warm cab local voice cues.
// Fails safely when AudioContext is locked prior to user gesture or muted by the player.

let audioCtx = null;
let noiseBuffer = null;
let muted = false;
let lastPlayMs = 0;

function getCtx() {
  if (muted || typeof window === 'undefined') return null;
  const Ctor = window.AudioContext || window.webkitAudioContext;
  if (!Ctor) return null;
  if (!audioCtx) {
    try {
      audioCtx = new Ctor();
    } catch {
      return null;
    }
  }
  if (audioCtx.state === 'suspended') {
    return null;
  }
  if (!noiseBuffer) {
    const sampleRate = audioCtx.sampleRate;
    const length = Math.floor(sampleRate * 0.4);
    noiseBuffer = audioCtx.createBuffer(1, length, sampleRate);
    const data = noiseBuffer.getChannelData(0);
    // Crackle-weighted white noise for authentic Barotrauma VHF headset static
    let hold = 0;
    for (let i = 0; i < length; i++) {
      if (i % 3 === 0) {
        hold = (Math.random() * 2 - 1) * (Math.random() < 0.08 ? 1.0 : 0.42);
      }
      data[i] = hold;
    }
  }
  return audioCtx;
}

export function unlockAudio() {
  if (typeof window === 'undefined') return;
  const Ctor = window.AudioContext || window.webkitAudioContext;
  if (!Ctor) return;
  if (!audioCtx) {
    try {
      audioCtx = new Ctor();
    } catch {
      return;
    }
  }
  if (audioCtx.state === 'suspended') {
    audioCtx.resume().catch(() => {});
  }
}

export function isMuted() {
  return muted;
}

export function toggleMute() {
  muted = !muted;
  return muted;
}

export function setMuted(val) {
  muted = Boolean(val);
}

function playNoiseBurst(ctx, t, dur, centerHz, q, gainPeak) {
  if (!noiseBuffer) return;
  const src = ctx.createBufferSource();
  src.buffer = noiseBuffer;
  const bp = ctx.createBiquadFilter();
  bp.type = 'bandpass';
  bp.frequency.setValueAtTime(centerHz, t);
  bp.Q.setValueAtTime(q, t);

  const g = ctx.createGain();
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(gainPeak, t + 0.012);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);

  src.connect(bp);
  bp.connect(g);
  g.connect(ctx.destination);
  src.start(t, Math.random() * 0.15, dur + 0.02);
}

function playTone(ctx, t, dur, f0, f1, type, gainPeak) {
  const osc = ctx.createOscillator();
  osc.type = type;
  osc.frequency.setValueAtTime(f0, t);
  if (f1 !== f0) {
    osc.frequency.exponentialRampToValueAtTime(Math.max(40, f1), t + dur);
  }
  const g = ctx.createGain();
  g.gain.setValueAtTime(0.0001, t);
  g.gain.exponentialRampToValueAtTime(gainPeak, t + 0.006);
  g.gain.exponentialRampToValueAtTime(0.0001, t + dur);

  osc.connect(g);
  g.connect(ctx.destination);
  osc.start(t);
  osc.stop(t + dur + 0.01);
}

/**
 * Play a Barotrauma-style communication sound effect for an appearing caption.
 * @param {'radio'|'local'|'emergency'|'stepped_on'|string} kind
 */
export function playChatSfx(kind) {
  const nowMs = performance.now();
  // Allow urgent interruptions/emergencies to cut through immediately; coalesce normal spam
  if (kind !== 'stepped_on' && kind !== 'emergency' && nowMs - lastPlayMs < 140) {
    return;
  }
  const ctx = getCtx();
  if (!ctx) return;
  lastPlayMs = nowMs;

  const t = ctx.currentTime + 0.005;

  if (kind === 'stepped_on') {
    // Barotrauma dual-carrier heterodyne screech + harsh stepped-on PTT snap
    playNoiseBurst(ctx, t, 0.22, 1650, 1.8, 0.16);
    playTone(ctx, t, 0.15, 1980, 1460, 'sawtooth', 0.055);
    playTone(ctx, t + 0.01, 0.14, 1790, 2120, 'square', 0.038);
    playTone(ctx, t + 0.16, 0.035, 380, 140, 'triangle', 0.06);
  } else if (kind === 'emergency') {
    // Degraded emergency VHF squelch + urgent dual-tone attention chirp
    playNoiseBurst(ctx, t, 0.24, 1900, 2.2, 0.13);
    playTone(ctx, t, 0.075, 1320, 1320, 'square', 0.045);
    playTone(ctx, t + 0.09, 0.085, 1760, 1760, 'square', 0.05);
    playNoiseBurst(ctx, t + 0.16, 0.11, 2400, 3.0, 0.08);
  } else if (kind === 'radio') {
    // Classic Barotrauma headset radio: crisp PTT micro-click -> bandpass squelch -> transceive chirp -> tail click
    playTone(ctx, t, 0.022, 1150, 420, 'triangle', 0.065);
    playNoiseBurst(ctx, t + 0.01, 0.095, 1750, 2.4, 0.095);
    playTone(ctx, t + 0.028, 0.048, 2240, 1880, 'sine', 0.032);
    playNoiseBurst(ctx, t + 0.11, 0.055, 2100, 3.2, 0.045);
  } else {
    // Local cab speech (proximity non-radio): soft warm acoustic breath/voice pop, no VHF static
    playTone(ctx, t, 0.045, 310, 220, 'sine', 0.042);
    playNoiseBurst(ctx, t + 0.005, 0.035, 680, 1.2, 0.025);
  }
}

export function playCutsceneSwell() {
  const ctx = getCtx();
  if (!ctx) return;
  const t = ctx.currentTime + 0.01;
  playTone(ctx, t, 0.65, 110, 165, 'sine', 0.048);
  playTone(ctx, t + 0.04, 0.55, 220, 330, 'triangle', 0.028);
  playNoiseBurst(ctx, t, 0.25, 900, 1.2, 0.025);
}

export function playCutsceneCut() {
  const ctx = getCtx();
  if (!ctx) return;
  const t = ctx.currentTime + 0.005;
  playTone(ctx, t, 0.09, 140, 62, 'sine', 0.055);
  playNoiseBurst(ctx, t, 0.045, 1300, 1.8, 0.022);
}

export function playElevatorDing() {
  const ctx = getCtx();
  if (!ctx) return;
  const t = ctx.currentTime + 0.01;
  playTone(ctx, t, 0.32, 880, 880, 'sine', 0.045);
  playTone(ctx, t + 0.14, 0.45, 1174.66, 1174.66, 'sine', 0.042);
}
