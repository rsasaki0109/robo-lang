"""Optional browser checks; requires Playwright and a Chromium installation.

Run after cargo build --release:
    python3 scripts/test_viewer.py --screenshots target/viewer
"""

import argparse
import json
import math
from pathlib import Path
import shutil
import subprocess
import tempfile

from playwright.sync_api import sync_playwright


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--robo", default="target/release/robo")
    parser.add_argument("--chromium", default=shutil.which("chromium") or shutil.which("google-chrome"))
    parser.add_argument("--screenshots", type=Path)
    args = parser.parse_args()
    binary = str(Path(args.robo).resolve())
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="robo-viewer-") as scratch, sync_playwright() as p:
        options = {"headless": True, "args": ["--no-sandbox"]}
        if args.chromium:
            options["executable_path"] = args.chromium
        browser = p.chromium.launch(**options)
        failures, requests = [], []
        pages = []

        def load(name, source, flags=()):
            destination = Path(scratch) / f"{name}.html"
            input_path = str(source) if isinstance(source, Path) else "-"
            stdin = None if isinstance(source, Path) else source
            result = subprocess.run(
                [binary, *flags, "--html", str(destination), input_path],
                input=stdin, text=True, capture_output=True, check=True,
            )
            assert not result.stderr, result.stderr
            page = browser.new_page(viewport={"width": 1440, "height": 1000})
            page.on("pageerror", lambda error: failures.append(str(error)))
            page.on("request", lambda request: requests.append(request.url))
            # Loading the HTML directly also verifies there are no network assets.
            page.set_content(destination.read_text(), wait_until="load")
            pages.append(page)
            return page

        def seek(page, index):
            page.locator("#timeline").evaluate(
                "(element, value) => { element.value = String(value); element.dispatchEvent(new Event('input')); }",
                index,
            )

        def finite_geometry(page):
            assert page.locator("#grid line").count() <= 60
            assert page.evaluate("""() => [...document.querySelectorAll('svg *')].every(
                element => [...element.attributes].every(attribute => !/NaN|Infinity/.test(attribute.value)))""")

        wall = ("--obstacle", "2", "-1", "2.1", "1")
        page = load("detour", Path("examples/visualization.robo"), wall)
        data = json.loads(page.locator("#simulation-data").text_content())
        assert len(data["frames"]) == 15
        assert page.locator("#x").inner_text() == "3.000 m"
        assert page.locator("#elapsed").inner_text() == "12.000 s"
        assert page.locator("#obstacles rect").count() == 1
        final_trail = page.locator("#trail").get_attribute("d")
        assert final_trail.count("L") == 9
        if args.screenshots:
            page.screenshot(path=str(args.screenshots / "detour.png"), full_page=True)
        page.get_by_role("button", name="先頭", exact=True).click()
        assert page.locator("#distance").inner_text() == "2.000 m"
        assert "L" not in page.locator("#trail").get_attribute("d")
        assert page.locator("#previous").is_disabled()
        page.get_by_role("button", name="進む", exact=True).click()
        assert page.locator("#action").inner_text() == "speed(0.500m/s)"
        page.get_by_role("button", name="戻る", exact=True).click()
        assert page.locator("#timeline").input_value() == "0"
        seek(page, 7)
        assert page.locator("#x").inner_text() == "1.500 m"
        assert page.locator("#distance").inner_text() == "0.500 m"
        assert page.locator("#trail").get_attribute("d").count("L") == 6
        seek(page, 8)
        assert page.locator("#heading").inner_text() == "90.000 deg"
        ray = page.locator("#sensor-ray")
        assert float(ray.get_attribute("x1")) == float(ray.get_attribute("x2"))
        assert float(ray.get_attribute("y2")) < float(ray.get_attribute("y1"))
        assert "7行 1列" in page.locator("#source-location").inner_text()
        page.locator("#timeline").press("Home")
        assert page.locator("#timeline").input_value() == "0"
        page.locator("#timeline").press("ArrowRight")
        assert page.locator("#timeline").input_value() == "1"
        page.locator("#timeline").press("End")
        assert page.locator("#timeline").input_value() == "14"
        finite_geometry(page)
        print("PASS: states, source locations, trail, orientation, seeking, keyboard controls")

        for toggle, group in [("#show-sensor", "#sensor"), ("#show-trail", "#trail")]:
            page.locator(toggle).uncheck()
            assert page.locator(group).get_attribute("visibility") == "hidden"
            page.locator(toggle).check()
            assert page.locator(group).get_attribute("visibility") == "visible"
        print("PASS: sensor and trail visibility")

        page.locator("#playback-speed").select_option("4")
        page.get_by_role("button", name="再生", exact=True).click()
        page.wait_for_function("() => Number(document.getElementById('timeline').value) > 0")
        page.get_by_role("button", name="一時停止", exact=True).click()
        paused = page.locator("#timeline").input_value()
        page.wait_for_timeout(200)
        assert page.locator("#timeline").input_value() == paused
        seek(page, 13)
        page.get_by_role("button", name="再生", exact=True).click()
        page.wait_for_function("() => document.getElementById('timeline').value === '14'")
        assert page.locator("#play").inner_text() == "再生"
        assert page.locator("#next").is_disabled()
        page.get_by_role("button", name="再生", exact=True).click()
        assert page.locator("#timeline").input_value() == "0"
        page.get_by_role("button", name="先頭", exact=True).click()
        print("PASS: playback, pause, speed, end, restart")

        page.set_viewport_size({"width": 390, "height": 844})
        seek(page, 14)
        assert page.evaluate("() => document.documentElement.scrollWidth <= window.innerWidth")
        if args.screenshots:
            page.screenshot(path=str(args.screenshots / "detour-mobile.png"), full_page=True)
        print("PASS: mobile layout without horizontal overflow")

        empty = load("empty", "")
        assert empty.locator("#play").is_disabled()
        assert empty.locator("#previous").is_disabled()
        assert empty.locator("#next").is_disabled()
        assert empty.locator("#log").inner_text() == "（出力なし）"
        finite_geometry(empty)
        print("PASS: empty program and disabled controls")

        malicious = "</script><script>globalThis.pwned=1;</script><img src=x onerror=globalThis.pwned=2>__ROBO_DATA__ 日本語"
        escaped = malicious.replace("\\", "\\\\").replace('"', '\\"')
        hostile = load("hostile", f'''struct Label {{ text: string }}
            enum Message {{ Text(string) }}
            fn echo(text: string) -> string {{ return text + ""; }}
            let label = Label(text: "{escaped}");
            match Message::Text(echo(label.text)) {{ Message::Text(text) => {{ print(text); }} }}''')
        assert hostile.locator("#log").inner_text() == malicious
        assert hostile.evaluate("() => typeof globalThis.pwned") == "undefined"
        assert hostile.locator("#log img, #log script").count() == 0
        print("PASS: program output remains text, including script-like content")

        huge = load("huge-coordinates", "speed(2m/s); move(1e308m); turn(90deg); move(1e308m);")
        finite_geometry(huge)
        assert huge.locator("#x").inner_text() == "1.000e+308 m"
        huge_range = load("huge-range", "", ("--sensor-range", "1.7976931348623157e308"))
        finite_geometry(huge_range)
        assert math.isfinite(float(huge_range.locator("#sensor-ray").get_attribute("x2")))
        print("PASS: extreme finite coordinates and sensor ranges")

        negative = load("negative", "move(-2m); turn(-90deg); move(1m);", ("--obstacle", "-4", "-2", "-3", "0"))
        assert negative.locator("#x").inner_text() == "-2.000 m"
        assert negative.locator("#y").inner_text() == "-1.000 m"
        assert negative.locator("#heading").inner_text() == "270.000 deg"
        finite_geometry(negative)
        print("PASS: reverse movement and negative world coordinates")

        modular = load("modules", Path("examples/modules/main.robo"))
        assert modular.locator("#x").inner_text() == "0.000 m"
        assert modular.locator("#y").inner_text() == "0.000 m"
        assert "modules/motion.robo" in modular.locator("#source-location").inner_text()
        seek(modular, 1)
        assert "modules/main.robo" in modular.locator("#source-location").inner_text()
        seek(modular, 2)
        assert "modules/motion.robo" in modular.locator("#source-location").inner_text()
        assert "5行" in modular.locator("#source-location").inner_text()
        finite_geometry(modular)
        print("PASS: modular route playback tracks entry and imported source files")

        states = load("states", Path("examples/states.robo"), wall)
        assert states.locator("#x").inner_text() == "1.500 m"
        assert states.locator("#elapsed").inner_text() == "3.000 s"
        assert "State::Stopped" in states.locator("#log").inner_text()
        state_data = json.loads(states.locator("#simulation-data").text_content())
        assert len(state_data["frames"]) == 8
        seek(states, 0)
        assert states.locator("#x").inner_text() == "0.000 m"
        seek(states, 7)
        assert states.locator("#x").inner_text() == "1.500 m"
        finite_geometry(states)
        print("PASS: enum state controller stops before obstacles and preserves playback")

        strings = load("strings", Path("examples/strings.robo"))
        assert strings.locator("#x").inner_text() == "1.500 m"
        assert strings.locator("#elapsed").inner_text() == "3.000 s"
        log = strings.locator("#log").inner_text()
        assert "完了: R-01 🤖" in log
        assert "現在位置 / 仕上げ: 1.5m" in log
        assert "文字数: 6" in log and "先頭: R" in log
        string_data = json.loads(strings.locator("#simulation-data").text_content())
        assert len(string_data["frames"]) == 4
        seek(strings, 0)
        assert strings.locator("#x").inner_text() == "0.000 m"
        seek(strings, 3)
        assert strings.locator("#x").inner_text() == "1.500 m"
        finite_geometry(strings)
        if args.screenshots:
            strings.screenshot(path=str(args.screenshots / "strings.png"), full_page=True)
        print("PASS: typed Unicode task logs and sensor conversions preserve playback")

        tasks = load("tasks", Path("examples/tasks.robo"))
        assert tasks.locator("#x").inner_text() == "1.500 m"
        assert tasks.locator("#elapsed").inner_text() == "3.500 s"
        assert "点検完了" in tasks.locator("#log").inner_text()
        assert "追加作業" not in tasks.locator("#log").inner_text()
        task_data = json.loads(tasks.locator("#simulation-data").text_content())
        assert len(task_data["frames"]) == 5
        seek(tasks, 3)
        assert tasks.locator("#action").inner_text() == "wait(0.500s)"
        assert tasks.locator("#x").inner_text() == "0.500 m"
        assert tasks.locator("#elapsed").inner_text() == "1.500 s"
        seek(tasks, 4)
        assert tasks.locator("#x").inner_text() == "1.500 m"
        blocked = load("tasks-blocked", Path("examples/tasks.robo"), ("--obstacle", "1", "-1", "1.1", "1"))
        assert blocked.locator("#x").inner_text() == "0.500 m"
        assert "停止: 点検B" in blocked.locator("#log").inner_text()
        finite_geometry(tasks)
        finite_geometry(blocked)
        if args.screenshots:
            tasks.screenshot(path=str(args.screenshots / "tasks.png"), full_page=True)
        print("PASS: for task iteration, skipped waits, early finish, and obstacle stops preserve playback")

        history = load("history", Path("examples/history.robo"))
        assert history.locator("#x").inner_text() == "0.000 m"
        assert history.locator("#elapsed").inner_text() == "4.000 s"
        log = history.locator("#log").inner_text()
        assert "R-01 🤖 / 計測数: 5" in log
        assert "最新位置: 1m / 時刻: 2s" in log
        assert "保存した履歴: 5" in log and "帰還: 0m" in log
        history_data = json.loads(history.locator("#simulation-data").text_content())
        assert len(history_data["frames"]) == 10
        seek(history, 5)
        assert history.locator("#x").inner_text() == "1.000 m"
        assert history.locator("#elapsed").inner_text() == "2.000 s"
        seek(history, 6)
        assert history.locator("#x").inner_text() == "0.750 m"
        assert history.locator("#action").inner_text() == "move(-0.250m)"
        seek(history, 9)
        assert history.locator("#x").inner_text() == "0.000 m"
        blocked_history = load("history-blocked", Path("examples/history.robo"), ("--obstacle", "1", "-1", "1.1", "1"))
        assert blocked_history.locator("#x").inner_text() == "0.000 m"
        assert blocked_history.locator("#elapsed").inner_text() == "2.000 s"
        assert "保存した履歴: 3" in blocked_history.locator("#log").inner_text()
        finite_geometry(history)
        finite_geometry(blocked_history)
        if args.screenshots:
            history.screenshot(path=str(args.screenshots / "history.png"), full_page=True)
        print("PASS: growing sensor history, copied snapshots, and popped return steps preserve playback")

        generics = load("generics", Path("examples/generics.robo"))
        assert generics.locator("#x").inner_text() == "0.500 m"
        assert generics.locator("#elapsed").inner_text() == "0.500 s"
        log = generics.locator("#log").inner_text()
        assert 'Box<string>(value: "R-01 🤖")' in log
        assert 'Option<string>::Some("ready")' in log
        assert "Option<distance>::None" in log and "no tasks" in log
        assert "Box<distance>(value: 0.5m)" in log
        generic_data = json.loads(generics.locator("#simulation-data").text_content())
        assert len(generic_data["frames"]) == 2
        seek(generics, 0)
        assert generics.locator("#x").inner_text() == "0.000 m"
        seek(generics, 1)
        assert generics.locator("#action").inner_text() == "move(0.500m)"
        finite_geometry(generics)
        if args.screenshots:
            generics.screenshot(path=str(args.screenshots / "generics.png"), full_page=True)
        print("PASS: concrete generic type names, empty Option fallback, and robot playback")

        match_values = load("match-values", Path("examples/match_values.robo"))
        assert match_values.locator("#x").inner_text() == "0.750 m"
        assert match_values.locator("#elapsed").inner_text() == "1.250 s"
        log = match_values.locator("#log").inner_text()
        assert "fallback: no reading" in log and "position: 0.5m" in log
        assert "advance: 0.25m" in log and "pause: 0.5s" in log
        assert "finish" in log
        match_data = json.loads(match_values.locator("#simulation-data").text_content())
        assert len(match_data["frames"]) == 4
        seek(match_values, 0)
        assert match_values.locator("#x").inner_text() == "0.000 m"
        seek(match_values, 1)
        assert match_values.locator("#x").inner_text() == "0.500 m"
        seek(match_values, 2)
        assert match_values.locator("#action").inner_text() == "move(0.250m)"
        assert match_values.locator("#x").inner_text() == "0.750 m"
        seek(match_values, 3)
        assert match_values.locator("#action").inner_text() == "wait(0.500s)"
        assert match_values.locator("#elapsed").inner_text() == "1.250 s"
        assert "match_values.robo" in match_values.locator("#source-location").inner_text()
        finite_geometry(match_values)
        if args.screenshots:
            match_values.screenshot(path=str(args.screenshots / "match-values.png"), full_page=True)
        print("PASS: match expression values, generic fallbacks, task branching, and playback")

        if_values = load("if-values", Path("examples/if_values.robo"))
        assert if_values.locator("#x").inner_text() == "0.750 m"
        assert if_values.locator("#elapsed").inner_text() == "1.250 s"
        log = if_values.locator("#log").inner_text()
        assert "step: 0.5m" in log and "status: advancing" in log and "second" in log
        if_data = json.loads(if_values.locator("#simulation-data").text_content())
        assert len(if_data["frames"]) == 4
        seek(if_values, 0)
        assert if_values.locator("#x").inner_text() == "0.000 m"
        seek(if_values, 1)
        assert if_values.locator("#action").inner_text() == "move(0.500m)"
        seek(if_values, 2)
        assert if_values.locator("#x").inner_text() == "0.750 m"
        seek(if_values, 3)
        assert if_values.locator("#action").inner_text() == "wait(0.500s)"
        assert "if_values.robo" in if_values.locator("#source-location").inner_text()
        finite_geometry(if_values)
        if args.screenshots:
            if_values.screenshot(path=str(args.screenshots / "if-values.png"), full_page=True)
        print("PASS: conditional expression values, else-if selection, and playback")

        stdlib = load("stdlib", Path("examples/stdlib.robo"))
        assert stdlib.locator("#x").inner_text() == "0.250 m"
        assert stdlib.locator("#elapsed").inner_text() == "0.250 s"
        log = stdlib.locator("#log").inner_text()
        for text in ["empty: true", "fallback: 0m", "latest: 0.25m", "error: true", "[0.5m, 0.25m]"]:
            assert text in log, text
        stdlib_data = json.loads(stdlib.locator("#simulation-data").text_content())
        assert len(stdlib_data["frames"]) == 2
        seek(stdlib, 0)
        assert stdlib.locator("#x").inner_text() == "0.000 m"
        seek(stdlib, 1)
        assert stdlib.locator("#action").inner_text() == "move(0.250m)"
        assert "stdlib.robo" in stdlib.locator("#source-location").inner_text()
        finite_geometry(stdlib)
        if args.screenshots:
            stdlib.screenshot(path=str(args.screenshots / "stdlib.png"), full_page=True)
        print("PASS: optional array access, result fallbacks, preserved history, and playback")

        assert not failures, failures
        assert not requests, requests
        for page in pages:
            page.close()
        browser.close()
        print("PASS: no JavaScript errors or network requests")


if __name__ == "__main__":
    main()
