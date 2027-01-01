// Reads `SurfaceFlinger --latency` dumps, split by "## name", and sums up when each frame was shown.
import fs from 'node:fs';
for (const block of fs.readFileSync(process.argv[2], 'utf8').split(/^## /m).slice(1)) {
  const [name, ...lines] = block.split('\n');
  if (name.trim() === 'end') continue;
  const shown = lines.map(l => l.trim().split(/\s+/).map(Number)).filter(x => x.length === 3 && x[1] > 0 && x[1] < 9e18).map(x => x[1] / 1e6);
  // Longer gaps are pauses between movements, not slow frames. When opening the home they are the wait itself.
  const gaps = shown.slice(1).map((x, i) => x - shown[i]).filter(x => x < (/^home/.test(name) ? 2000 : 250)).sort((a, b) => a - b);
  if (!gaps.length) { console.log(`${name.trim().padEnd(14)} no frames`); continue; }
  const at = p => gaps[Math.floor((gaps.length - 1) * p)].toFixed(0);
  console.log(`${name.trim().padEnd(14)} ${shown.length} frames, ${(1000 * gaps.length / gaps.reduce((a, b) => a + b, 0)).toFixed(0)} fps moving, half under ${at(.5)} ms, 90% under ${at(.9)} ms, worst ${at(1)} ms`);
}
