"""R1 — the Arabic centring target (charter hypothesis H-3, roadmap «R1»).

Modules:
  stimuli      the stimulus generator: real Chromium buttons measured with `tastir measure`, and the
               box, ink, baseline and teeth-band geometry of every label, from the Tastir core
  normal       the standard normal CDF, one algorithm shared with the experiment app (JavaScript)
  questplus    QUEST+ (Watson 2017) on a fixed grid: the reference the app's port is tested against
  observers    synthetic observers for simulation only (never data)
  analysis     the pre-registered analysis: PSE per cell, prediction error of every named target,
               the decision rule
  simulate     the power and convergence study (simulation, labelled as such)

Nothing here stands in for a participant. Simulated responses are written with
`"simulation": true` and the analysis refuses to mix them with human data.
"""

REPO_SENTINEL = "Cargo.toml"
