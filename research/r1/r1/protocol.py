"""The session protocol of R1: one place for every number the app and the analysis share.

Changing any value here after the pre-registration is approved is a deviation (PREREGISTRATION.md
§11) and changes `PROTOCOL_VERSION`.
"""
PROTOCOL_VERSION = "r1-protocol/0.1"

TRIALS_PER_CELL = 20          # QUEST+ trials for every cell (fixed by the simulation, simulation/README.md)
CATCH_PER_CELL = 1            # attention trials per cell (not given to QUEST+)
CATCH_FRACTION_OF_GAP = 0.6   # a catch moves the ink centre by 0.6 of the gap between ink and button edge
BLOCKS = 4
ITI_MS = 300                  # blank screen between trials
JITTER = {"x": 80, "y": 40}   # integer CSS px, uniform in [-x, x] and [-y, y], button position on screen
KEYS = {"up": "ArrowUp", "down": "ArrowDown"}
MIN_DPR = 2                   # device pixels per CSS px; must also be an integer (browser zoom 100 %)
MIN_VIEWPORT = [800, 600]     # CSS px

COLORS = {"page": "#FFFFFF", "button_fill": "#EEF1F5", "button_stroke": "#7A8594", "text": "#111418"}
BUTTON_RADIUS = 8             # CSS px; the stroke is 1 CSS px, inside the button

# Practice (with feedback, not analysed): labels the experiment does not use, far off centre.
PRACTICE = [("plex_ar-02", -1), ("noto_ar-10", +1), ("amiri-13", +1),
            ("plex_ar-02", +1), ("noto_ar-10", -1), ("bar", -1)]

# Exclusion thresholds (PREREGISTRATION.md §7), used by the analysis
CATCH_MIN_ACCURACY = 0.80
MIN_COMPLETED_FRACTION = 0.90
MIN_MEDIAN_RT_MS = 300
MAX_SAME_KEY_FRACTION = 0.90
BOUNDARY_MARGIN = 0.5         # CSS px: a PSE this close to the edge of the QUEST+ range is flagged
MAX_FLAGGED_CELL_FRACTION = 0.25

# Decision rule (PREREGISTRATION.md §6)
MARGIN_PX = 0.5               # smallest meaningful difference in prediction error, CSS px at 16 px
SLOPE_SPLIT = 0.5             # the slope that separates "tracks the ink" from "fixed per font"
CI_LEVEL = 0.95
