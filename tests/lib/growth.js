// How a function's cost grows with its input, for tests that guard against runaway time: the CPU time of a large input over
// a small one's, measured side by side, so the answer is the same on a slow or busy PC (a limit in ms is not). Work in
// proportion to the input gives about their sizes' ratio, quadratic work its square.
const MIN = 150;   // ms of CPU a measurement takes at least: Windows counts it in ticks of ~16 ms

// CPU ms of one run(), averaged over as many runs as fill MIN
function cost(run) {
  const from = process.cpuUsage();
  for (let n = 1; ; n++) {
    run();
    const { user, system } = process.cpuUsage(from), ms = (user + system) / 1000;
    if (ms >= MIN) return ms / n;
  }
}

function growth(small, large) {
  cost(small);   // (compiled and warm before it counts)
  return cost(large) / cost(small);
}

module.exports = { growth };
