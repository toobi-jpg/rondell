// The event sounds (sound.rs EVENTS), synthesized here, never edited by hand: node tools/sounds.js
//   assets/sounds/Open.wav     a ring appears: a soft airy rise
//   assets/sounds/Choose.wav   an action is picked: a soft rounded pop
//   assets/sounds/Done.wav     an action finished: a light two-note rising chime
//   assets/sounds/Error.wav    an action failed: a soft low two-note falling tone
// As the hover sounds are: 44.1 kHz, 24-bit, stereo (both channels alike), at most 375 ms (sound.rs LONGEST), each
// scaled to LOUD, its loudest 50 ms about as loud as theirs (-22 to -30 dBFS). Every sound fades in and out, so it
// starts and ends on silence (no click). The noise is seeded: a rerun writes the same bytes.
const fs = require("fs");
const path = require("path");
const out = path.join(__dirname, "..", "assets", "sounds");

const RATE = 44100;
const TAU = 2 * Math.PI;
// Each sound's loudest 50 ms window (RMS, dBFS): the tones a little under the hover clicks, as they last longer
const LOUD = { Open: -29, Choose: -26, Done: -28, Error: -28 };

// A sound of `ms` milliseconds from f(t) (t in seconds), faded in over `inMs` and out over the last `outMs` (raised cosine)
function render(ms, f, inMs = 2, outMs = 30) {
  const n = Math.round(RATE * ms / 1000), a = RATE * inMs / 1000, b = RATE * outMs / 1000;
  const s = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const up = i < a ? 0.5 - 0.5 * Math.cos(Math.PI * i / a) : 1;
    const down = n - 1 - i < b ? 0.5 - 0.5 * Math.cos(Math.PI * (n - 1 - i) / b) : 1;
    s[i] = f(i / RATE) * up * down;
  }
  return s;
}

// A note from `at` s: partials [ratio, level, decay s] of `hz`, each fading exponentially, after a `rise` s attack
const note = (hz, at, partials, rise = 0.004) => (t) => {
  const u = t - at;
  if (u < 0) return 0;
  const env = u < rise ? Math.sin(Math.PI / 2 * u / rise) : 1;
  return env * partials.reduce((sum, [r, level, decay]) => sum + level * Math.exp(-u / decay) * Math.sin(TAU * hz * r * u), 0);
};

// Seeded white noise, -1 to 1
function noise(seed) {
  let x = seed >>> 0;
  return () => { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; return x / 2147483648 - 1; };
}

const SOUNDS = {
  // A sine gliding up from 420 to 700 Hz under a breath of noise whose low-pass opens with it; a slow swell, then gone
  Open: () => {
    const rnd = noise(7);
    let phase = 0, lp = 0;
    return render(300, (t) => {
      const k = Math.min(t / 0.22, 1);
      const hz = 420 * Math.pow(700 / 420, k);
      phase += TAU * hz / RATE;
      const env = Math.pow(Math.sin(Math.PI * Math.min(t / 0.28, 1)), 1.6);
      const cut = 1 - Math.exp(-TAU * (900 + 2600 * k) / RATE);
      lp += cut * (rnd() - lp);
      return env * (Math.sin(phase) + 0.12 * Math.sin(2 * phase) + 0.9 * lp);
    }, 20, 30);
  },
  // A short sine whose pitch drops from 1100 to 480 Hz as it dies away, with a little body an octave down
  Choose: () => {
    let phase = 0;
    return render(160, (t) => {
      const hz = 480 + 620 * Math.exp(-t / 0.012);
      phase += TAU * hz / RATE;
      return Math.exp(-t / 0.022) * (Math.sin(phase) + 0.35 * Math.sin(phase / 2));
    }, 1.5, 40);
  },
  // E5 then B5, bell-like: the fundamental rings longest, its 2nd and 3rd partials fade first
  Done: () => {
    const bell = [[1, 1, 0.11], [2, 0.22, 0.05], [3, 0.06, 0.03]];
    const a = note(659.25, 0, bell), b = note(987.77, 0.085, bell);
    return render(375, (t) => 0.8 * a(t) + b(t), 2, 40);
  },
  // G4 then D4, rounder than Done's (a soft 2nd partial, no bell), each fading a little slower
  Error: () => {
    const tone = [[1, 1, 0.1], [2, 0.3, 0.05]];
    const a = note(392, 0, tone, 0.008), b = note(293.66, 0.11, tone, 0.008);
    return render(375, (t) => a(t) + 0.9 * b(t), 2, 40);
  },
};

// The loudest 50 ms window's RMS of s, in dBFS
function loudest(s) {
  const w = Math.round(RATE * 0.05);
  let best = 0;
  for (let a = 0; a + w <= s.length; a += Math.round(w / 4)) {
    let q = 0;
    for (let i = a; i < a + w; i++) q += s[i] * s[i];
    best = Math.max(best, Math.sqrt(q / w));
  }
  return 20 * Math.log10(best);
}

// A 24-bit stereo PCM WAV of s, the same in both channels
function wav(s) {
  const data = Buffer.alloc(s.length * 6);
  for (let i = 0; i < s.length; i++) {
    const v = Math.max(-8388608, Math.min(8388607, Math.round(s[i] * 8388607)));
    data.writeIntLE(v, i * 6, 3);
    data.writeIntLE(v, i * 6 + 3, 3);
  }
  const head = Buffer.alloc(44);
  head.write("RIFF", 0, "ascii");
  head.writeUInt32LE(36 + data.length, 4);
  head.write("WAVEfmt ", 8, "ascii");
  head.writeUInt32LE(16, 16);
  head.writeUInt16LE(1, 20);       // PCM
  head.writeUInt16LE(2, 22);       // channels
  head.writeUInt32LE(RATE, 24);
  head.writeUInt32LE(RATE * 6, 28);
  head.writeUInt16LE(6, 32);       // block: 2 channels × 3 bytes
  head.writeUInt16LE(24, 34);
  head.write("data", 36, "ascii");
  head.writeUInt32LE(data.length, 40);
  return Buffer.concat([head, data]);
}

for (const [name, make] of Object.entries(SOUNDS)) {
  const s = make();
  const gain = Math.pow(10, (LOUD[name] - loudest(s)) / 20);
  let peak = 0;
  for (let i = 0; i < s.length; i++) { s[i] *= gain; peak = Math.max(peak, Math.abs(s[i])); }
  fs.writeFileSync(path.join(out, name + ".wav"), wav(s));
  console.log(`${name}.wav  ${Math.round(s.length / RATE * 1000)} ms  peak ${(20 * Math.log10(peak)).toFixed(1)} dBFS  loudest 50 ms ${LOUD[name]} dBFS`);
}
