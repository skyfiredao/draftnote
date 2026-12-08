import functools
import http.server
import json
from pathlib import Path
import threading

from selenium import webdriver
from selenium.webdriver.common.by import By
from selenium.webdriver.support.ui import WebDriverWait


ROOT = Path(__file__).resolve().parents[1]
DIAGRAM = '''flowchart TD
  A["开始<br/>中文标签"] --> B[分支甲]
  A --> C[分支乙]
  A --> D[分支丙]
  B --> E[汇合]
  C --> E
  D --> F[下一步]
  E --> F
  F --> G[结束]
  F --> H["$$x^2 + y^2 = z^2$$"]
  classDef custom fill:#123456,stroke:#abcdef,color:#ffffff
  class A custom
  style G fill:#654321,stroke:#fedcba
'''
SNAPSHOT = '''
const svg = document.querySelector('#preview-pane pre.mermaid svg');
return {
  nodes: [...svg.querySelectorAll('g.node')].map(n => n.getAttribute('transform')),
  paths: [...svg.querySelectorAll('path.flowchart-link')].map(p => p.getAttribute('d')),
  points: [...svg.querySelectorAll('path.flowchart-link')].map(p => p.getAttribute('data-points')),
  fill: getComputedStyle(svg.querySelector('g.node.custom rect')).fill,
  styledFill: getComputedStyle([...svg.querySelectorAll('g.node')].find(n => n.textContent.includes('结束')).querySelector('rect')).fill,
  label: svg.querySelector('foreignObject').textContent,
  htmlLabel: !!svg.querySelector('foreignObject br'),
  themeFill: getComputedStyle([...svg.querySelectorAll('g.node')].find(n => n.textContent.includes('分支甲')).querySelector('rect')).fill,
  rounded: svg.querySelector('g.node.custom rect').getAttribute('rx'),
};
'''


class Handler(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return
        super().do_GET()

    def log_message(self, *_):
        pass


def stub(body, theme):
    return '''
localStorage.clear();
localStorage.setItem('theme', %s);
window.ipcCalls = [];
window.stubNote = {id: 'synthetic', title: 'Synthetic Mermaid', tags: [],
  body: %s, filetype: 'md', updated_at: '2026-01-01T00:00:00Z'};
window.__TAURI_INTERNALS__ = {
  transformCallback: () => 1,
  invoke: async (cmd, args) => {
    window.ipcCalls.push(cmd);
    if (cmd === 'list_notes') return [window.stubNote];
    if (cmd === 'load_note') return window.stubNote;
    if (cmd === 'plugin:event|listen') return 1;
    if (cmd === 'revision_list') return [{sha: 'synthetic-sha', date: '2026-01-01T00:00:00Z'}];
    if (cmd === 'revision_body') return window.stubNote.body;
    throw new Error('Unexpected IPC: ' + cmd);
  }
};
''' % (json.dumps(theme), json.dumps(body))


def preview(driver, url, layout=None, theme="dark", extra=""):
    config = "" if layout is None else f"---\nconfig:\n  layout: {layout}\n---\n"
    body = "# Synthetic Mermaid\n\n```mermaid\n" + config + DIAGRAM + "```\n" + extra
    injection = driver.execute_cdp_cmd("Page.addScriptToEvaluateOnNewDocument", {"source": stub(body, theme)})
    try:
        driver.get(url)
    finally:
        driver.execute_cdp_cmd("Page.removeScriptToEvaluateOnNewDocument", {"identifier": injection["identifier"]})
    wait = WebDriverWait(driver, 30)
    wait.until(lambda d: "开始" in d.find_element(By.CSS_SELECTOR, ".cm-content").text)
    driver.find_element(By.ID, "preview").click()
    wait.until(lambda d: d.find_elements(By.CSS_SELECTOR, "#preview-pane pre.mermaid svg g.node"))
    return driver.execute_script(SNAPSHOT)


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=str(ROOT / "dist")))
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    options = webdriver.ChromeOptions()
    for arg in ["--headless", "--no-sandbox", "--disable-dev-shm-usage", "--window-size=1440,1000"]:
        options.add_argument(arg)
    options.set_capability("goog:loggingPrefs", {"browser": "ALL"})
    driver = webdriver.Chrome(options=options)
    try:
        url = f"http://127.0.0.1:{server.server_port}/"
        default = preview(driver, url)
        elk = preview(driver, url, "elk")
        dagre = preview(driver, url, "dagre")
        assert default["nodes"] == elk["nodes"] and default["paths"] == elk["paths"], "App default geometry differs from explicit ELK"
        assert default["nodes"] != dagre["nodes"] and default["paths"] != dagre["paths"], "App default is still Dagre, not ELK"
        assert default["paths"] and all(default["points"]), "Missing routing data"
        routing = driver.execute_script('''
return arguments[0].map(value => JSON.parse(atob(value)));
''', default["points"])
        segments = 0
        bends = 0
        for points in routing:
            for a, b in zip(points, points[1:]):
                assert abs(a["x"] - b["x"]) < 0.01 or abs(a["y"] - b["y"]) < 0.01, f"Non-orthogonal segment: {a} -> {b}"
                segments += 1
            bends += max(0, len(points) - 2)
        assert bends > 0, "Fixture did not exercise routing bends"
        print(f"PASS default == ELK != Dagre; {len(default['nodes'])} nodes, {len(default['paths'])} edges, {segments} orthogonal segments, {bends} bends", flush=True)

        light = preview(driver, url, theme="light", extra='<script>window.injected = true</script><img src="data:," onerror="window.injected = true"><p id="synthetic-unsafe" style="color:red">safe</p>\n\n```json metadata\n{"中文": true}\n```\n\n```unknown\n<div>& value</div>\n```\n\n```\n<script>plain</script>\n```')
        for rendered in [default, light]:
            assert rendered["fill"] == "rgb(18, 52, 86)", rendered
            assert rendered["styledFill"] == "rgb(101, 67, 33)", rendered
            assert "中文标签" in rendered["label"] and rendered["htmlLabel"], rendered
            assert rendered["rounded"] in [None, "0"], rendered
        assert default["themeFill"] != light["themeFill"], "Theme toggle lost native dark/default colors"
        sanitized = driver.execute_script("return {injected: window.injected === true, surviving: [...document.querySelectorAll('#preview-pane script, #preview-pane [onerror], #synthetic-unsafe[style]')].map(n => n.outerHTML)}")
        assert not sanitized["injected"] and not sanitized["surviving"], sanitized
        assert driver.find_element(By.CSS_SELECTOR, "#preview-pane code.language-json").text == '{"中文": true}'
        assert driver.find_element(By.CSS_SELECTOR, "#preview-pane code.language-unknown").text == '<div>& value</div>'
        assert driver.find_element(By.CSS_SELECTOR, "#preview-pane pre > code:not([class])").text == '<script>plain</script>'
        assert driver.find_elements(By.CSS_SELECTOR, "#preview-pane .katex"), "Mermaid math label did not render with the KaTeX override"
        print("PASS classic appearance, dark/light themes, classDef/custom style, Chinese HTML labels, Markdown/code fences, sanitization", flush=True)

        driver.find_element(By.ID, "toggle-theme").click()
        WebDriverWait(driver, 30).until(lambda d: d.find_elements(By.CSS_SELECTOR, "#preview-pane svg g.node"))
        assert driver.execute_script(SNAPSHOT)["themeFill"] == default["themeFill"]
        assert "maximum-scale" not in driver.find_element(By.CSS_SELECTOR, 'meta[name="viewport"]').get_attribute("content")
        driver.find_element(By.ID, "preview").click()
        assert "maximum-scale=1.0" in driver.find_element(By.CSS_SELECTOR, 'meta[name="viewport"]').get_attribute("content")
        driver.execute_script("document.querySelector('#note-list li').dispatchEvent(new MouseEvent('contextmenu', {bubbles:true, clientX:200, clientY:200}))")
        driver.find_element(By.CSS_SELECTOR, '#ctx-menu [data-action="history"]').click()
        WebDriverWait(driver, 10).until(lambda d: d.find_elements(By.CSS_SELECTOR, "#rev-list .rev-item"))
        driver.find_element(By.CSS_SELECTOR, "#rev-list .rev-item").click()
        WebDriverWait(driver, 10).until(lambda d: "中文标签" in d.find_element(By.ID, "rev-diff").text)
        calls = driver.execute_script("return window.ipcCalls")
        assert set(calls) <= {"list_notes", "load_note", "plugin:event|listen", "revision_list", "revision_body"}, calls
        print("PASS theme rerender, preview zoom, history; read-only synthetic IPC: " + json.dumps(calls), flush=True)
        logs = driver.get_log("browser")
        print("Browser logs: " + json.dumps(logs), flush=True)
        assert not [entry for entry in logs if entry["level"] in {"SEVERE", "WARNING"}], logs
    finally:
        driver.quit()
        server.shutdown()
        thread.join()


if __name__ == "__main__":
    main()
