"""Runs one scenario in a hidden, muted Brave with a copy of the extension loaded, and writes
down everything that happened. Run it on two versions and compare the results:

    python tests/compare.py <extension folder> <result.json> [port]

The test media has no sound in it (all samples are zero)."""
import base64
import http.server
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

from cdp import WS

HERE = os.path.dirname(os.path.abspath(__file__))
EXT, OUT = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
PORT = int(sys.argv[3]) if len(sys.argv) > 3 else 9450
BRAVE = os.environ.get("BRAVE", r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe")

VIDEO = "<video id=m src=/media/video.mp4 width=320 height=180></video>"
PAGES = {
    "/video": ("", f"""<title>Video page</title>{VIDEO}<script>
        window.did = [];
        navigator.mediaSession.metadata = new MediaMetadata({{title: 'Silent film', artist: 'Nobody',
            artwork: [{{src: '/small.png', sizes: '64x64'}}, {{src: '/big.png', sizes: '512x512'}}]}});
        for (const a of ['nexttrack', 'previoustrack']) navigator.mediaSession.setActionHandler(a, (d) => did.push(d.action));
        </script>"""),
    "/song": ("", """<title>Song page</title><meta property="og:image" content="/cover.png">
        <script>window.m = new Audio('/media/song.m4a')</script>"""),
    "/strict": ("default-src 'none'; media-src 'self'; require-trusted-types-for 'script'; trusted-types 'none'",
                f"<title>Strict page</title>{VIDEO}"),
    "/outer": ("", "<title>Frame page</title><iframe src=/inner width=400 height=300></iframe>"),
    "/inner": ("", f"<title>Inner page</title>{VIDEO}"),
    "/muted": ("", "<title>Muted page</title><video id=m src=/media/video.mp4 muted autoplay></video>"),
    "/quiet": ("", "<title>Quiet page</title><style>body{background:#eef;height:3000px}</style><h1>Just text</h1>"),
}


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        if path in PAGES:
            csp, html = PAGES[path]
            self.answer(200, "text/html", b"<!doctype html>" + html.encode(), {"Content-Security-Policy": csp} if csp else {})
        elif path.startswith("/media/"):
            with open(HERE + path, "rb") as f:
                data = f.read()
            kind = "video/mp4" if path.endswith("mp4") else "audio/mp4"
            a, b = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or "bytes=0-").groups()
            a, b = int(a), min(int(b or len(data) - 1), len(data) - 1)
            self.answer(206, kind, data[a:b + 1], {"Accept-Ranges": "bytes", "Content-Range": f"bytes {a}-{b}/{len(data)}"})
        else:
            self.answer(404, "text/plain", b"", {})

    def answer(self, code, kind, body, more):
        self.send_response(code)
        for k, v in {"Content-Type": kind, "Content-Length": str(len(body)), **more}.items():
            self.send_header(k, v)
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *a):
        pass


class Page(WS):
    def run(self, code, gesture=False):
        r = self.call("Runtime.evaluate", {"expression": code, "awaitPromise": True, "returnByValue": True, "userGesture": gesture})
        r = r.get("result", {})
        if "exceptionDetails" in r:
            raise RuntimeError(r["exceptionDetails"].get("exception", {}).get("description", str(r)))
        return r.get("result", {}).get("value")

    # The bubble lives in a closed shadow root; the browser's tools may look inside.
    def bubble(self, code):
        def find(n):
            if n["nodeName"].lower() == "glass-sound-root":
                return n
            for c in n.get("children", []) + n.get("shadowRoots", []):
                if f := find(c):
                    return f
        host = find(self.call("DOM.getDocument", {"depth": -1, "pierce": True})["result"]["root"])
        if not host:
            return None
        node = self.call("DOM.resolveNode", {"backendNodeId": host["shadowRoots"][0]["backendNodeId"]})["result"]["object"]["objectId"]
        r = self.call("Runtime.callFunctionOn", {"objectId": node, "functionDeclaration": "function(){const $=(s)=>this.querySelector(s);"
                      "const box=(s)=>{const r=$(s).getBoundingClientRect();return [r.x,r.y,r.width,r.height].map(Math.round)};return " + code + "}",
                      "returnByValue": True})
        return r["result"]["result"].get("value")

    def front(self):
        self.call("Page.bringToFront")  # a tab in the back draws nothing
        time.sleep(0.4)

    def mouse(self, kind, x, y, **more):
        self.call("Input.dispatchMouseEvent", {"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1, **more})

    def click(self, x, y):
        self.mouse("mouseMoved", x, y, button="none")
        self.mouse("mousePressed", x, y)
        self.mouse("mouseReleased", x, y)

    def picture(self, name):
        r = self.call("Page.captureScreenshot", {"format": "png"})
        with open(OUT.replace(".json", f"-{name}.png"), "wb") as f:
            f.write(base64.b64decode(r["result"]["data"]))


def tool(path, method="GET"):
    with urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{PORT}{path}", method=method), timeout=10) as r:
        return json.load(r) if "close" not in path else None


def open_page(url):
    """Opens a tab and waits until its page is really there."""
    page = Page(tool("/json/new?about:blank", "PUT")["webSocketDebuggerUrl"])
    page.call("Page.navigate", {"url": url})
    until("loaded: " + url, lambda: page.run("location.href !== 'about:blank' && document.readyState === 'complete'"), 15)
    return page


def until(what, check, seconds=6):
    end = time.time() + seconds
    while time.time() < end:
        try:
            if v := check():
                return v
        except (RuntimeError, KeyError, TypeError):
            pass
        time.sleep(0.1)
    results["never happened: " + what] = True


results = {}
CARDS = """[...document.querySelectorAll('.card:not(.leaving)')].sort((a, b) => a.style.order - b.style.order).map((c) => {
    const t = (s) => c.querySelector(s).textContent, has = (s, k) => c.querySelector(s).classList.contains(k);
    return { title: t('.title'), artist: t('.artist'), host: t('.host'), classes: [...c.classList].sort().join(' '), length: t('.dur'),
      badge: t('.badge'), art: (c.querySelector('.art').getAttribute('src') || '').replace(/localhost:\\d+/, '').slice(0, 30), next: !c.querySelector('.next').disabled,
      seek: !has('.seek', 'hidden'), pip: !has('.pip', 'hidden'), pipOn: has('.pip', 'on'), loop: has('.loop', 'on'), volume: t('.volpct'),
      play: c.querySelector('.play').title, mute: c.querySelector('.mute').title };
})"""
# Tabs that answer at the same moment come in any order, so most checks look at them by name.
BY_NAME = CARDS + ".sort((a, b) => a.title.localeCompare(b.title))"
HELP = """window.card = (title) => [...document.querySelectorAll('.card:not(.leaving)')].find((c) => c.querySelector('.title').textContent === title);
window.press = (title, what) => { card(title).querySelector(what).click(); };
window.slide = (title, what, v) => { const i = card(title).querySelector(what); i.value = v;
    i.dispatchEvent(new Event('input', { bubbles: true })); i.dispatchEvent(new Event('change', { bubbles: true })); };"""


def scenario(base):
    pages = {p: open_page(base + p) for p in ["/quiet", "/video", "/song", "/strict", "/outer", "/muted"]}
    video, song, strict, outer, quiet = (pages[p] for p in ["/video", "/song", "/strict", "/outer", "/quiet"])
    for p in (video, strict):
        until("video ready", lambda: p.run("document.readyState === 'complete' && m.readyState > 0"))
    worker = until("background", lambda: next(t for t in tool("/json/list") if t["type"] == "service_worker"))
    ext = worker["url"].split("/")[2]

    # ---------- the bubble ----------
    where = "({at: box('.bubble'), classes: [...$('.wrap').classList].sort().join(' '), label: $('.bubble').getAttribute('aria-label'), count: $('.count').textContent})"
    quiet.front()
    until("bubble on the page", lambda: quiet.bubble("$('.bubble').className === 'bubble'"))
    time.sleep(0.5)
    results["bubble"] = quiet.bubble(where)
    results["bubble on a strict page"] = until("strict bubble", lambda: strict.bubble(where))
    results["one bubble per page"] = [p.run("document.querySelectorAll('glass-sound-root').length") for p in pages.values()]
    results["view"] = quiet.run("[innerWidth, innerHeight, document.documentElement.clientWidth]")
    x, y, w, h = results["bubble"]["at"]
    quiet.mouse("mouseMoved", x + w / 2, y + h / 2, button="none")
    until("panel loads on hover", lambda: quiet.bubble("!!$('iframe')"))
    results["hover opens nothing"] = quiet.bubble("$('.wrap').classList.contains('open')")
    quiet.click(x + w / 2, y + h / 2)
    time.sleep(1.2)
    results["open"] = quiet.bubble("({...%s, win: box('.win'), wave: box('.wave'), origin: $('.win').style.transformOrigin, expanded: $('.bubble').getAttribute('aria-expanded'), halo: +$('.halo').style.opacity > 0})" % where)
    quiet.picture("open")
    quiet.call("Input.dispatchKeyEvent", {"type": "keyDown", "key": "Escape", "code": "Escape", "windowsVirtualKeyCode": 27})
    results["Escape closes"] = until("Escape", lambda: quiet.bubble("!$('.wrap').classList.contains('open')"))
    quiet.click(x + w / 2, y + h / 2)
    until("opens again", lambda: quiet.bubble("$('.wrap').classList.contains('open')"))
    quiet.click(40, 40)
    results["a click outside closes"] = until("outside", lambda: quiet.bubble("!$('.wrap').classList.contains('open')"))
    quiet.mouse("mousePressed", x + w / 2, y + h / 2)
    for step in range(1, 9):
        quiet.mouse("mouseMoved", x + w / 2 - step * 110, 300 + step * 5, buttons=1)
    results["held"] = quiet.bubble("({at: box('.bubble').slice(2), dragging: $('.bubble').classList.contains('dragging')})")
    quiet.mouse("mouseReleased", x + w / 2 - 880, 340)
    time.sleep(1.2)
    results["dragged"] = quiet.bubble(where)

    whole_browser = Page(tool("/json/version")["webSocketDebuggerUrl"])
    behind = whole_browser.call("Target.createTarget", {"url": base + "/quiet?behind", "background": True})["result"]["targetId"]
    behind = Page(f"ws://127.0.0.1:{PORT}/devtools/page/{behind}")
    until("a tab in the back", lambda: behind.run("document.hidden && document.readyState === 'complete' && location.search === '?behind'"))
    time.sleep(1)
    print("bubbles in a tab nobody has looked at yet:", behind.run("document.querySelectorAll('glass-sound-root').length"))
    behind.front()
    results["a tab opened in the back, once you look at it"] = until("bubble when looked at", lambda: behind.bubble(where))

    # ---------- players ----------
    for p in (video, song, strict):
        p.run("m.play()", gesture=True)
        time.sleep(0.3)
    outer.run("frames[0].m.play()", gesture=True)
    time.sleep(0.5)
    panel = open_page(f"chrome-extension://{ext}/panel.html")
    until("four cards", lambda: panel.run("document.querySelectorAll('.card').length") == 4)
    time.sleep(0.7)
    panel.run(HELP)
    panel.front()
    results["position is saved"] = panel.run("chrome.storage.local.get('gsPos').then((s) => ({side: s.gsPos.side, y: +s.gsPos.y.toFixed(2)}))")
    results["and used in other tabs"] = song.bubble(where)
    results["cards"] = panel.run(BY_NAME)
    results["summary"] = panel.run("document.getElementById('summary').textContent")
    panel.picture("panel")

    def after(name, do, page, look, want=None):
        panel.run(do)
        if want is None:
            time.sleep(0.4)
        else:
            until(name, lambda: page.run(look) == want)
        results[name] = page.run(look)

    silent = "'Silent film'"
    panel.front()
    after("pause", f"press({silent}, '.play')", video, "m.paused", True)
    results["a paused card goes last"] = until("paused card last", lambda: panel.run(CARDS)[-1]["title"] == "Silent film")
    after("play", f"press({silent}, '.play')", video, "m.paused", False)
    panel.run(f"press({silent}, '.play')")
    until("paused again", lambda: video.run("m.paused"))
    after("seek", f"slide({silent}, '.seekbar', 500)", video, "Math.round(m.currentTime)", 30)
    results["time shown"] = panel.run(f"card({silent}).querySelector('.cur').textContent")
    after("back 10", f"press({silent}, '.back')", video, "Math.round(m.currentTime)", 20)
    after("forward 10", f"press({silent}, '.fwd')", video, "Math.round(m.currentTime)", 30)
    after("volume", f"slide({silent}, '.volbar', 40)", video, "m.volume", 0.4)
    after("volume 0", f"slide({silent}, '.volbar', 0)", video, "m.volume", 0)
    results["volume 0 looks"] = panel.run(f"card({silent}).querySelector('.mute').title + card({silent}).querySelector('.mute').innerHTML.length")
    after("volume back", f"slide({silent}, '.volbar', 70)", video, "m.volume", 0.7)
    after("loop", f"press({silent}, '.loop')", video, "m.loop", True)
    after("loop off", f"press({silent}, '.loop')", video, "m.loop", False)
    after("next", f"press({silent}, '.next')", video, "did.join()", "nexttrack")
    after("previous", f"press({silent}, '.prev')", video, "did.join()", "nexttrack,previoustrack")
    after("previous without a site button", "press('Song page', '.prev')", song, "m.currentTime < 3", True)
    after("inside a frame: seek", "slide('Frame page', '.seekbar', 250)" if any(c["title"] == "Frame page" for c in results["cards"]) else "slide('Inner page', '.seekbar', 250)",
          outer, "Math.abs(frames[0].m.currentTime - 15) < 3", True)
    after("a player muted by the page", "0", video, "m.muted = true, m.play(), 1", 1)
    until("looks muted", lambda: panel.run(f"card({silent}).classList.contains('muted')"))
    results["looks muted"] = panel.run(f"card({silent}).className")
    after("unmute", f"press({silent}, '.mute')", video, "m.muted", False)
    tabs_muted = "chrome.tabs.query({}).then((t) => t.filter((t) => t.mutedInfo.muted).map((t) => t.title).sort())"
    after("mute", f"press({silent}, '.mute')", panel, tabs_muted, ["Video page"])
    after("mute all", "muteAll.click()", panel, tabs_muted + ".then((t) => t.length)", 4)
    until("button changes", lambda: panel.run("muteAll.textContent") == "Unmute all")
    results["mute all says"] = panel.run("muteAll.textContent")
    after("unmute all", "muteAll.click()", panel, tabs_muted, [])
    after("pause all", "pauseAll.click()", song, "m.paused", True)
    time.sleep(0.6)
    results["everything paused"] = [video.run("m.paused"), strict.run("m.paused"), outer.run("frames[0].m.paused")]
    results["summary when paused"] = panel.run("document.getElementById('summary').textContent")
    results["cards at the end"] = panel.run(BY_NAME)

    panel.run(f"press({silent}, '.pip')", gesture=True)
    until("picture in picture", lambda: video.run("document.pictureInPictureElement === m"))
    time.sleep(0.4)
    results["picture in picture"] = [video.run("document.pictureInPictureElement === m"), panel.run(f"card({silent}).querySelector('.pip').className")]
    panel.run(f"press({silent}, '.pip')", gesture=True)
    until("and back", lambda: video.run("!document.pictureInPictureElement"))
    time.sleep(0.3)
    results["and back"] = [video.run("!document.pictureInPictureElement"), panel.run(f"card({silent}).querySelector('.pip').className")]

    # ---------- the badge, and tabs that change or close ----------
    bg = Page(next(t for t in tool("/json/list") if t["type"] == "service_worker")["webSocketDebuggerUrl"])
    bg.run("const q = chrome.tabs.query; chrome.tabs.query = async (f) => (f.audible ? [{id: 1}, {id: 2}, {id: 3}] : q.call(chrome.tabs, f)); 1")
    strict.call("Page.navigate", {"url": base + "/quiet?2"})
    until("card leaves with its page", lambda: panel.run("document.querySelectorAll('.card').length") == 3)
    results["cards after leaving the page"] = [c["title"] for c in panel.run(BY_NAME)]
    tool("/json/close/" + next(t["id"] for t in tool("/json/list") if t["url"].endswith("/song")))
    until("count", lambda: quiet.bubble("$('.count').textContent") == "3")
    time.sleep(0.8)
    results["badge"] = bg.run("chrome.action.getBadgeText({})")
    quiet.front()
    results["count on the bubble"] = quiet.bubble(where)
    results["cards after closing a tab"] = [c["title"] for c in panel.run(BY_NAME)]
    results["what is remembered"] = bg.run("new Promise((r) => setTimeout(r, 1200)).then(() => chrome.storage.session.get('gsPlayers')).then((s) => Object.values(s.gsPlayers).map((f) => Object.values(f).map((p) => p.title))) ")

    # ---------- toolbar button, hiding on a site ----------
    toggle = "chrome.tabs.query({}).then((t) => chrome.tabs.sendMessage(t.find((t) => t.url.endsWith('/quiet')).id, {type: 'gs-toggle'}, {frameId: 0}))"
    results["toolbar button answers"] = panel.run(toggle)
    results["toolbar button opens"] = until("toolbar", lambda: quiet.bubble("$('.wrap').classList.contains('open')"))
    time.sleep(1.5)
    results["open on the left, with music"] = quiet.bubble("({win: box('.win'), origin: $('.win').style.transformOrigin})")
    quiet.picture("playing")
    frames = [t for t in tool("/json/list") if t["type"] == "iframe" and "panel.html?embed" in t["url"]]
    if frames:
        inner = Page(frames[-1]["webSocketDebuggerUrl"])
        results["hide button"] = until("site button", lambda: inner.run("siteToggle.textContent"))
        inner.run("siteToggle.click()")
        results["hidden here"] = until("hidden", lambda: quiet.bubble("$('.wrap').classList.contains('site-hidden')"))
        until("text", lambda: inner.run("siteToggle.textContent").startswith("Show"))
        results["show button"] = inner.run("siteToggle.textContent")
        results["hidden in other tabs"] = until("hidden elsewhere", lambda: video.bubble("$('.wrap').classList.contains('site-hidden')"))
        results["saved"] = panel.run("chrome.storage.local.get('gsHidden')")
        inner.run("siteToggle.click()")
        until("shown again", lambda: not quiet.bubble("$('.wrap').classList.contains('site-hidden')"))
        inner.run("closeBtn.click()")
        results["close button"] = until("closed", lambda: quiet.bubble("!$('.wrap').classList.contains('open')"))
    else:
        results["panel frame found"] = False

    # ---------- the extension is reloaded while pages are open ----------
    whole_browser.call("Extensions.loadUnpacked", {"path": EXT})
    time.sleep(3)
    results["after a reload: bubbles"] = [p.run("document.querySelectorAll('glass-sound-root').length") for p in (quiet, video, outer)]
    quiet.front()
    bx, by, *_ = quiet.bubble("box('.bubble')")
    quiet.click(bx + 28, by + 28)
    results["after a reload: bubble opens"] = until("bubble opens after a reload", lambda: quiet.bubble("$('.wrap').classList.contains('open') && !!$('iframe')"))
    video.run("m.play()", gesture=True)
    time.sleep(0.5)
    again = open_page(f"chrome-extension://{ext}/panel.html")
    again.front()
    until("card after reload", lambda: again.run("document.querySelectorAll('.card').length") >= 1)
    time.sleep(0.5)
    again.run(HELP)
    results["after a reload: cards"] = [c["title"] for c in again.run(BY_NAME)]
    again.run(f"press({silent}, '.play')")
    results["after a reload: pause"] = until("pause after reload", lambda: video.run("m.paused"))


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    profile = tempfile.mkdtemp(prefix="gs-probe-")
    brave = subprocess.Popen([BRAVE, f"--user-data-dir={profile}", f"--remote-debugging-port={PORT}", "--headless=new", "--no-first-run",
                              "--mute-audio", "--enable-unsafe-extension-debugging", "--window-size=1200,800", "--disable-features=DisableLoadExtensionCommandLineSwitch",
                              f"--load-extension={EXT}", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(80):
            try:
                if any(t["type"] == "service_worker" for t in tool("/json/list")):
                    break
            except OSError:
                pass
            time.sleep(0.25)
        scenario(f"http://localhost:{server.server_port}")
    finally:
        with open(OUT, "w", encoding="utf-8") as f:
            json.dump(results, f, indent=1)
        subprocess.run(["taskkill", "/PID", str(brave.pid), "/T", "/F"], capture_output=True)
        time.sleep(1)
        shutil.rmtree(profile, ignore_errors=True)


if __name__ == "__main__":
    main()
