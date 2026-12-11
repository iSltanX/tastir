import subprocess
from pathlib import Path

import tastir

# The probe reads the page in Chromium and saves the fonts it was drawn with.
subprocess.run(["npx", "--no-install", "tastir-probe", "page.html", "--out", "build/fragment.json"],
               check=True, capture_output=True)

# The core computes the ink of every glyph from those fonts, then checks the scene.
scene = tastir.measure(Path("build/fragment.json").read_text(encoding="utf-8"),
                       sorted(Path("build/fragment.fonts").iterdir()))
report = tastir.check(scene, Path("contract.json").read_text(encoding="utf-8"), as_object=True)

summary = report["summary"]
print(f"{summary['violation']} violation, {summary['pass']} pass, {summary['abstain']} abstain")
for finding in report["findings"]:
    outcome = finding["outcome"]
    why = outcome["reason"] if outcome["status"] == "abstain" else f"{outcome['measured']['value']:.2f}px from centre"
    print(f"{outcome['status']:<9} {finding['elements'][0]:<9} {why}")
