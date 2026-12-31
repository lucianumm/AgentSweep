"""Run the real window against a synthetic profile. Needs a debug build.

python packaging/test_desktop.py [PROGRAM]      (on Linux, under xvfb-run)
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parent.parent
name = "agentsweep-desktop" + (".exe" if os.name == "nt" else "")
program = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "target/debug" / name
with tempfile.TemporaryDirectory(prefix="agentsweep-ui-", ignore_cleanup_errors=True) as tmp:
    home = Path(tmp) / "home"
    subprocess.run([sys.executable, root / "packaging/demo_home.py", home, "--scale", "0.02"], check=True, stdout=subprocess.DEVNULL)
    env = {**os.environ, "AGENTSWEEP_HOME": str(home), "AGENTSWEEP_UI_TEST": "1"}
    env.pop("AGENTSWEEP_DATA", None)
    run = subprocess.run([program], env=env, capture_output=True, encoding="utf-8", errors="replace", timeout=90)
    result = next((json.loads(l[8:]) for l in run.stdout.splitlines() if l.startswith("UI_TEST ")), None)
    if not result or not result["ok"]:
        sys.exit(f"UI test failed: {result}\n{run.stderr}")
print("UI test passed")
