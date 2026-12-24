// Makes kill-warning.wav, the sound of a kill warning (#508), so it is
// Polarized's own and under its license. Two rising notes, well below full
// volume, higher than most of EVE's own sound.
//
//   node crates/app/sounds/kill-warning.mjs
import { writeFileSync } from "node:fs";

const RATE = 44100;
/** The loudest sample, where 1 is full volume. */
const PEAK = 0.3;
const SECONDS = 0.7;
/** When each note starts, in seconds, and its pitch in Hz: E5, then A5. */
const NOTES = [
  [0, 659.26],
  [0.14, 880],
];
/** How loud each note's harmonics are, beginning with the note itself. */
const HARMONICS = [1, 0.35, 0.15];
/** A soft start and end, in seconds, so that neither clicks. */
const ATTACK = 0.008;
const RELEASE = 0.03;
/** How fast a note fades: the seconds until it is down to 1/e. */
const DECAY = 0.13;

const samples = Array.from({ length: Math.round(RATE * SECONDS) }, (_, i) => {
  const at = i / RATE;
  let sum = 0;
  for (const [start, pitch] of NOTES) {
    const t = at - start;
    if (t < 0) continue;
    const loudness = Math.min(1, t / ATTACK) * Math.exp(-t / DECAY);
    HARMONICS.forEach((harmonic, n) => {
      sum += loudness * harmonic * Math.sin(2 * Math.PI * pitch * (n + 1) * t);
    });
  }
  return sum * Math.min(1, (SECONDS - at) / RELEASE);
});
const loudest = samples.reduce((max, s) => Math.max(max, Math.abs(s)), 0);

// A WAV file: a header of 44 bytes, then 16-bit mono samples.
const data = Buffer.alloc(samples.length * 2);
samples.forEach((s, i) => data.writeInt16LE(Math.round((s / loudest) * PEAK * 32767), i * 2));
const header = Buffer.alloc(44);
header.write("RIFF", 0);
header.writeUInt32LE(36 + data.length, 4);
header.write("WAVEfmt ", 8);
header.writeUInt32LE(16, 16);
header.writeUInt16LE(1, 20); // PCM
header.writeUInt16LE(1, 22); // mono
header.writeUInt32LE(RATE, 24);
header.writeUInt32LE(RATE * 2, 28);
header.writeUInt16LE(2, 32);
header.writeUInt16LE(16, 34);
header.write("data", 36);
header.writeUInt32LE(data.length, 40);
writeFileSync(new URL("kill-warning.wav", import.meta.url), Buffer.concat([header, data]));
