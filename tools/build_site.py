#!/usr/bin/env python3
"""Builds the Floppa Shot website (https://floppashot.pages.dev) into site/.

Version: 1.0.0 (2026-12-18)

Same design system as floppaboost.pages.dev and floppacrosshair.pages.dev (fonts, header, footer, security headers,
sitemap rules), with a terracotta accent taken from the app icon. Facts on the site come from the project itself:
  - version, date, SHA-256 and sizes from site/version.json and the files next to it
  - the patch notes from site/changelog.json (written by release.sh)
It also writes sitemap.xml (lastmod = the day a page really changed, kept in tools/site_lastmod.json), robots.txt,
llms.txt, security.txt, 404.html, the icons and the share picture assets/og.png. The only script is the shared footer.

Never moves /FloppaShot.exe, /floppa-shot-linux-x86_64 or /version.json (the app's updater relies on them).
Usage: python3 tools/build_site.py   (release.sh runs it)
"""
import datetime
import hashlib
import html
import io
import json
import pathlib
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "site"
SRC = ROOT / "tools" / "site"
HOST = "https://floppashot.pages.dev"
PATREON = "https://www.patreon.com/c/kianfloppa"
IMPRINT = "https://mein.online-impressum.de/kianfloppa/"
CONTACT = "https://floppaland.com/contact/"
DISCORD = "https://discord.gg/eMkAEEGpPB"
GITHUB = "https://github.com/KianFloppa/floppa-shot"
BING = "9A0A752A0233CA00ADC194C65C154B3F"  # same Bing Webmaster code on every KianFloppa site
INDEXNOW_KEY = "3e8a51c09d7f4b62a1c5e7f2b9d04c18"
GOOGLE_FILE = "googlee3e2342532254b80.html"  # same Google Search Console verification file as the other KianFloppa sites
EXE = "FloppaShot.exe"
LIN = "floppa-shot-linux-x86_64"
TODAY = datetime.datetime.now(zoneinfo.ZoneInfo("Europe/Berlin")).date()
MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]

e = html.escape


def nice_date(iso):
    y, m, d = (int(x) for x in iso.split("-"))
    return f"{d} {MONTHS[m - 1]} {y}"


VERSION = json.loads((OUT / "version.json").read_text(encoding="utf-8"))
LOG = json.loads((OUT / "changelog.json").read_text(encoding="utf-8"))
VER = VERSION["version"]
UPDATED = nice_date(VERSION.get("date") or LOG[0]["date"])


def mb(name):
    return f"{(OUT / name).stat().st_size / 1_000_000:.1f} MB"


SIZE = mb(EXE)
LSIZE = mb(LIN)


# copy the shared assets first: page templates below hash them for cache busting
(OUT / "assets").mkdir(parents=True, exist_ok=True)
for _f in ("site.css", "kf-footer.css", "kf-footer.js"):
    (OUT / "assets" / _f).write_text((SRC / _f).read_text(encoding="utf-8"), encoding="utf-8")


def asset_v(name):
    return hashlib.sha256((OUT / "assets" / name).read_bytes()).hexdigest()[:10]


# ---------------------------------------------------------------- page frame

NAV = [("/features/", "Features"), ("/replace-snipping-tool/", "Replace Snipping Tool"), ("/patch-notes/", "Patch notes")]


def header(path):
    links = "".join(f'<a href="{h}"{" aria-current=\"page\"" if path == h else ""}>{t}</a>' for h, t in NAV)
    dl_cur = ' aria-current="page"' if path == "/download/" else ""
    return f"""<header class="top"><div class="wrap">
<a class="brand" href="/"><img src="/icon.png" alt="" width="32" height="32"><span>FLOPPA SHOT</span></a>
<nav aria-label="Main">{links}</nav>
<a class="top-dl" href="/download/"{dl_cur}>Download</a>
</div></header>"""


FOOTER = f"""<footer class="foot"><div class="wrap">
<div id="kf-footer" data-by="Made by" data-links="Legal imprint|{IMPRINT};Privacy|/privacy/;Terms|/legal/;Source code|{GITHUB}" data-note="Only official download: floppashot.pages.dev. Not affiliated with Microsoft. Windows is a trademark of Microsoft Corporation."></div>
</div></footer>
<script src="/assets/kf-footer.js?v={asset_v('kf-footer.js')}" defer></script>"""


def breadcrumbs(path, name):
    return {"@context": "https://schema.org", "@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": "Floppa Shot", "item": HOST + "/"},
        {"@type": "ListItem", "position": 2, "name": name, "item": HOST + path}]}


PAGES = {}


def page(path, title, desc, main, crumb=None, ld=None, noindex=False, extra_head=""):
    assert len(title) <= 70, title
    assert 50 <= len(desc) <= 160, (path, len(desc))
    canonical = HOST + path
    lds = list(ld or [])
    if crumb:
        lds.append(breadcrumbs(path, crumb))
    ld_html = "".join(f'<script type="application/ld+json">{json.dumps(x, ensure_ascii=False)}</script>\n' for x in lds)
    robots = '<meta name="robots" content="noindex">\n' if noindex else ""
    PAGES[path] = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<meta name="description" content="{e(desc)}">
{robots}<link rel="canonical" href="{canonical}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Floppa Shot">
<meta property="og:title" content="{e(title)}">
<meta property="og:description" content="{e(desc)}">
<meta property="og:url" content="{canonical}">
<meta property="og:image" content="{HOST}/assets/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="Floppa Shot: a fast screenshot tool without bloat">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#1a1d21">
<link rel="icon" type="image/png" href="/favicon.png">
<link rel="preload" href="/fonts/chakra-petch-latin-700-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/fonts/atkinson-hyperlegible-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/assets/site.css?v={asset_v('site.css')}">
<link rel="stylesheet" href="/assets/kf-footer.css?v={asset_v('kf-footer.css')}">
{extra_head}{ld_html}</head>
<body>
<a class="skip" href="#main">Skip to content</a>
{header(path)}
<main id="main">
{main}
</main>
{FOOTER}
</body>
</html>
"""


# ---------------------------------------------------------------- pages

AUTHOR = {"@type": "Person", "name": "KianFloppa", "url": "https://kianfloppa.pages.dev/"}
SHORT = "Floppa Shot: free, fast screenshot and screen recorder for Windows and Linux. Mark up, blur, copy text, record MP4. A Snipping Tool replacement, no bloat."
APP_LD = {
    "@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Floppa Shot", "alternateName": "FloppaShot",
    "description": SHORT, "applicationCategory": "MultimediaApplication", "applicationSubCategory": "Screenshot tool",
    "operatingSystem": "Windows 10, Windows 11, Linux",
    "softwareVersion": VER, "datePublished": "2026-12-19", "dateModified": VERSION.get("date", ""),
    "downloadUrl": HOST + "/download/", "fileSize": SIZE, "isAccessibleForFree": True,
    "license": "https://opensource.org/license/mit", "sameAs": [GITHUB],
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"}, "author": AUTHOR,
    "url": HOST + "/", "image": HOST + "/assets/og.png", "screenshot": HOST + "/assets/shot-editor.png",
}
SITE_LD = {"@context": "https://schema.org", "@type": "WebSite", "name": "Floppa Shot", "url": HOST + "/", "author": AUTHOR}
GH_SVG = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>'


def home():
    main = f"""<div class="wrap hero">
<div class="hero-text">
<h1>Screenshots, minus the&nbsp;bloat.</h1>
<p class="lede">Floppa Shot is a free screenshot tool for Windows and Linux, written in Rust. Press Print Screen, pick an area, and it's copied and saved. Mark it up, blur what's private, copy the text out of it, or record the screen as a video. It replaces the Windows Snipping Tool and waits in the background using almost no memory, so it opens the moment you press the key.</p>
<div class="hero-cta"><a class="btn-dl" href="/download/">Download for free</a> <a class="btn-src" href="{GITHUB}" rel="noopener">{GH_SVG}Source code</a></div>
<div class="open"><span>Open source, MIT license</span><span>No account, no ads</span><span>Windows and Linux</span></div>
<p class="meta">Version {VER}, updated {UPDATED}. One file, {SIZE} for Windows, no installer needed.</p>
</div>
<img class="shot" src="/assets/shot-overlay.png" width="1100" height="620" alt="Floppa Shot picking an area of the screen, with the rest darkened and the size shown">
</div>
<div class="wrap"><div class="facts">
<a class="fact" href="/features/#capture"><b>Print Screen and Win+Shift+S</b><span>Both keys open Floppa Shot instead of the Snipping Tool. The screen freezes, you pick the part you want.</span></a>
<a class="fact" href="/features/#capture"><b>Every way to pick</b><span>Rectangle, window, full screen, freehand or all screens at once, with an optional 3, 5 or 10 second delay.</span></a>
<a class="fact" href="/features/#editor"><b>Mark it up</b><span>Pen, highlighter, boxes, arrows and crop, with undo. Edits are copied right away.</span></a>
<a class="fact" href="/features/#blur"><b>Blur that really hides</b><span>Passwords and names are turned into solid blocks, which can't be sharpened back.</span></a>
<a class="fact" href="/features/#text"><b>Copy the text</b><span>Reads the text in a screenshot with the reader built into Windows. Nothing is uploaded.</span></a>
<a class="fact" href="/features/#recording"><b>Screen recording</b><span>Win+Shift+R records any area as an MP4 with sound, made by your graphics card so games keep their FPS.</span></a>
<a class="fact" href="/replace-snipping-tool/"><b>Replaces the Snipping Tool</b><span>Takes over the keys, starts with Windows, and can remove the Snipping Tool app. One click to undo.</span></a>
</div></div>
<div class="wrap narrow prose">
<h2>Why switch</h2>
<ul class="ticks">
<li><b>About 100 times smaller</b><span>One {SIZE} file. The Snipping Tool's app package has been measured at around 530 MB, so replacing it frees about half a gigabyte.</span></li>
<li><b>Ready the moment you press the key</b><span>It waits in the tray, so the screen freezes instantly, with no Store app to start first.</span></li>
<li><b>Quiet while you play</b><span>While it waits it does nothing at all: no animations, no timers, no background work. During a game, a screenshot opens a small native window instead of a big app.</span></li>
<li><b>Blur that really hides</b><span>Turns passwords and names into solid blocks. The Snipping Tool has nothing like it.</span></li>
<li><b>Recordings that don't cost FPS</b><span>Videos are made by the video encoder on your graphics card, the way game recorders do it, instead of by the CPU.</span></li>
<li><b>Stays out of the way</b><span>No account, no ads, no Store updates, and the Snipping Tool can be removed so Windows doesn't bring it back.</span></li>
<li><b>Also on Linux</b><span>The same app on Windows 10, Windows 11 and Linux, open source.</span></li>
</ul>
<h2>Floppa Shot and the Snipping Tool</h2>
<p>The Windows 11 Snipping Tool does a lot, but it's a Store app that starts slowly and keeps growing. Floppa Shot does the everyday parts quickly and leaves the rest out.</p>
{compare_table()}
<h2>The editor</h2>
<img class="shot wide" src="/assets/shot-editor.png" width="1000" height="560" alt="The Floppa Shot editor with a red box, an arrow and a blurred area on a screenshot" loading="lazy">
</div>
<div class="wrap"><div class="more"><h2>More free tools</h2><div class="more-list"><a href="https://floppanotepad.pages.dev/"><img src="/assets/more-floppa-notepad.png" alt="" width="40" height="40" loading="lazy"><span><b>Floppad</b>A fast notepad without AI or bloat. Replaces Windows Notepad.</span></a><a href="https://floppamedia.pages.dev/"><img src="/assets/more-floppa-media.png" alt="" width="40" height="40" loading="lazy"><span><b>Floppa Media</b>Pictures, videos and music in one fast player. Replaces Photos and Media Player.</span></a></div></div></div>
<div class="wrap"><div class="support">
<p><b>Free, no ads, no account.</b> Made by KianFloppa. Support on Patreon means more time for Floppa Shot and my other game projects and content.</p>
<a class="btn-line" href="{PATREON}" rel="noopener">Support on Patreon</a>
</div></div>"""
    page("/", "Floppa Shot: free, fast screenshot tool (Snipping Tool replacement)", SHORT, main, ld=[SITE_LD, APP_LD],
         extra_head=f'<meta name="msvalidate.01" content="{BING}">\n')


def compare_table():
    rows = [
        ("Print Screen, Win+Shift+S and Win+Shift+R", "Yes", "Yes"),
        ("Rectangle, window, full screen, freehand", "Yes", "Yes"),
        ("Delay before the screenshot", "3, 5 or 10 seconds", "3, 5 or 10 seconds"),
        ("Pen, highlighter and crop", "Yes", "Yes"),
        ("Boxes and arrows", "Yes", "Yes"),
        ("Blur or hide private parts", "Yes", "No"),
        ("Copy the text in a screenshot", "Yes", "Yes"),
        ("Screen recording (MP4 with sound)", "Yes", "Yes"),
        ("All screens in one screenshot", "Yes", "No"),
        ("Zoom in the editor", "Yes", "Yes"),
        ("Runs on Linux", "Yes", "No"),
        ("Open source", "Yes (MIT)", "No"),
    ]
    body = "".join(f'<tr><td>{e(a)}</td><td class="yes">{e(b)}</td><td class="no">{e(c)}</td></tr>' for a, b, c in rows)
    return f'<table class="cmp"><thead><tr><th></th><th>Floppa Shot</th><th>Windows Snipping Tool</th></tr></thead><tbody>{body}</tbody></table>'


SMARTSCREEN = f"""<div class="warn">
<h2>Windows will probably warn you once</h2>
<p>Floppa Shot is new and isn't code-signed yet, because a signing certificate costs money every year. So your browser and Windows SmartScreen may say they don't know it. It's a false alarm, and all of the code is <a href="{GITHUB}" rel="noopener">public on GitHub</a>.</p>
<ol class="steps">
<li>Your browser says the file isn't commonly downloaded: choose <b>Keep</b>.</li>
<li>Windows says <b>Windows protected your PC</b>: click <b>More info</b>, then <b>Run anyway</b>.</li>
</ol>
</div>"""


def download():
    main = f"""<div class="wrap narrow">
<h1>Download Floppa Shot</h1>
<p class="lede">Free, version {VER}, updated {UPDATED}. It updates itself when a new version comes out (you can switch that off).</p>
<div class="os">
<div class="dl-card"><h2>Windows</h2>
<a class="btn-dl" href="/{EXE}" download>Download for Windows</a>
<p class="meta">{EXE}, {SIZE}. Windows 10 and 11, 64-bit. Runs as it is; <b>Install</b> in its settings adds it to the Start menu.</p></div>
<div class="dl-card"><h2>Linux</h2>
<a class="btn-dl" href="/{LIN}" download>Download for Linux</a>
<p class="meta">{LIN}, {LSIZE}. 64-bit, glibc 2.31 or newer. X11 works directly; on Wayland it uses grim, gnome-screenshot or spectacle to read the screen.</p></div>
</div>
{SMARTSCREEN}
<h2 class="sub">Get started on Windows</h2>
<ol class="steps">
<li>Start {EXE}. From now on, Print Screen and Win+Shift+S open Floppa Shot. A small icon in the tray shows it's ready.</li>
<li>Open <b>Settings</b> and click <b>Install</b> under <b>Make it your screenshot tool</b>, and tick <b>Start with Windows</b> so the keys work right after you sign in.</li>
<li>Want the Snipping Tool gone? The same page removes it, and can bring it back. See <a href="/replace-snipping-tool/">Replace Snipping Tool</a>.</li>
</ol>
<h2 class="sub">Get started on Linux</h2>
<ol class="steps">
<li>Make the file runnable: <code>chmod +x {LIN}</code>, then start it: <code>./{LIN}</code>.</li>
<li>In <b>Settings</b>, <b>Install</b> copies it to <code>~/.local/bin</code> and adds it to your app menu. Bind <code>floppa-shot --capture</code> to a key (for example Print) in your desktop's keyboard settings.</li>
</ol>
<h2 class="sub">Stuck? Pick what you see</h2>
<details><summary>Your browser blocked the download</summary>
<p><b>Chrome</b>: press Ctrl+J to open your downloads, open the menu next to {EXE}, choose <b>Keep</b> (it may say <b>Download suspicious file</b>) and confirm.</p>
<p><b>Edge</b>: open the downloads (Ctrl+J), open the menu next to the file, choose <b>Keep</b>, then <b>Show more</b> and <b>Keep anyway</b>.</p>
<p><b>Firefox</b>: open the downloads list at the top right, right-click the file and choose <b>Allow Download</b>.</p>
<p>Only keep the file if you downloaded it from floppashot.pages.dev.</p>
</details>
<details><summary>Windows blocked it</summary>
<p><b>Windows protected your PC</b> (SmartScreen): click <b>More info</b>, then <b>Run anyway</b>. It shows because the app is new and not signed yet.</p>
<p><b>Smart App Control</b> blocked it: the app can't start while Smart App Control is on. Please don't switch Smart App Control off just for this: Windows can't switch it back on later without a reset.</p>
</details>
<details><summary>Your antivirus removed it</summary>
<p>Screenshot tools read the screen and watch for the Print Screen key, which some antivirus programs find suspicious. <b>Microsoft Defender</b>: open Windows Security, go to <b>Virus &amp; threat protection</b>, then <b>Protection history</b>, open the entry for {EXE} and choose <b>Restore</b> or <b>Allow on device</b>.</p>
</details>
<details><summary>Print Screen still opens the Snipping Tool</summary>
<p>Floppa Shot only takes the key while it runs: check for its icon in the tray. In its <b>Settings</b>, switch off <b>Windows' own Print Screen shortcut</b> so Windows stays out of it when Floppa Shot isn't running.</p>
</details>
<details id="check"><summary>Check that you got the real file</summary>
<p>Windows: open a command window in your Downloads folder and run <code>certutil -hashfile {EXE} SHA256</code>. Linux: <code>sha256sum {LIN}</code>. The result must be exactly this (version {VER}):</p>
<p>Windows: <code class="hash">{VERSION["windows"]["sha256"]}</code></p>
<p>Linux: <code class="hash">{VERSION["linux"]["sha256"]}</code></p>
</details>
<p class="small">Everything the app can do is on the <a href="/features/">features page</a>. Every version is in the <a href="/patch-notes/">patch notes</a>.</p>
<p class="small">Floppa Shot is free. If it helps you, you can <a href="{PATREON}" rel="noopener">support it on Patreon</a>.</p>
</div>"""
    page("/download/", "Download – Floppa Shot",
         f"Download Floppa Shot {VER} for Windows or Linux for free, and what to click when your browser or SmartScreen warns you about the new app.",
         main, crumb="Download")


def features():
    main = """<div class="wrap narrow prose">
<h1>Features</h1>
<p class="lede">The parts of a screenshot tool you use every day, quick to reach and nothing in the way.</p>
<h2 id="capture">Taking a screenshot</h2>
<ul class="ticks">
<li><b>Keys</b><span>Print Screen and Win+Shift+S on Windows, Win+Shift+R to record (each can be switched off). Floppa Shot waits in the tray, so the screen freezes the instant you press the key.</span></li>
<li><b>Rectangle</b><span>Drag over the part you want; the size in pixels is shown as you go.</span></li>
<li><b>Window</b><span>Point at a window and click: just that window, cut exactly at its edges.</span></li>
<li><b>Full screen</b><span>The whole monitor the mouse is on.</span></li>
<li><b>Freehand</b><span>Draw any shape; everything outside it becomes transparent.</span></li>
<li><b>All screens</b><span>With more than one monitor: every screen in one picture.</span></li>
<li><b>Delay</b><span>Wait 3, 5 or 10 seconds first, to catch a menu or a tooltip.</span></li>
<li><b>Copied and saved</b><span>Every screenshot goes to the clipboard and into Pictures\\Screenshots (the Snipping Tool's folder), and a small popup lets you open it in the editor. All of that can be changed.</span></li>
</ul>
<h2 id="editor">Editor</h2>
<ul class="ticks">
<li><b>Pen and highlighter</b><span>Seven colours and any line width.</span></li>
<li><b>Boxes and arrows</b><span>To point at the part that matters.</span></li>
<li><b>Crop</b><span>Cut the picture down afterwards, as often as you like.</span></li>
<li><b>Eraser and undo</b><span>Click a mark to remove it, or undo and redo every step (Ctrl+Z, Ctrl+Y).</span></li>
<li><b>Copied right away</b><span>Each edit goes to the clipboard as you make it, like the Snipping Tool. Save as PNG or JPEG with Ctrl+S.</span></li>
<li><b>Zoom</b><span>Ctrl and the mouse wheel zoom in where the mouse is, up to 16 times, for exact marks on small text. The wheel or the middle mouse button moves around; Ctrl+0 fits it back.</span></li>
<li><b>History</b><span>Your recent screenshots, one click to open them again.</span></li>
</ul>
<h2 id="recording">Screen recording</h2>
<ul class="ticks">
<li><b>Win+Shift+R</b><span>Pick a rectangle, a window or the whole screen, click Start, and after a 3 second countdown it records. Press Stop, or Win+Shift+R again.</span></li>
<li><b>MP4 with sound</b><span>H.264 video with what your PC plays (games, videos, calls), at 30 or 60 frames per second, saved in Videos\\Screen Recordings. Plays everywhere, from phones to Discord.</span></li>
<li><b>Light on games</b><span>The picture is read straight from the graphics card and encoded by its own video encoder, the way game recorders work, so the CPU stays free.</span></li>
<li><b>Nothing extra in the video</b><span>The recording bar and the frame around the area never show up in the recording. The mouse pointer does.</span></li>
<li><b>Linux</b><span>Records X11 desktops with ffmpeg, if it's installed.</span></li>
</ul>
<h2 id="blur">Blur that really hides</h2>
<p>Drag the blur over a password, an email address or a name and it becomes solid blocks of colour. A soft blur can sometimes be sharpened back into readable text; blocks this size can't.</p>
<h2 id="text">Copy the text</h2>
<p>One click reads the text in a screenshot and copies it. On Windows it uses the text reader built into Windows (the same one the Snipping Tool and Photos use), in the languages you have installed, so nothing is uploaded anywhere. On Linux it uses tesseract, if it's installed.</p>
<h2 id="light">Light on your PC</h2>
<p>A small native app written in Rust, one file. While it waits for the key it does nothing at all: no animations, no timers, no background work. The editor and the capture screen are only created when you need them.</p>
<h2>Good to know</h2>
<ul class="ticks">
<li><b>Settings</b><span>Saved in <code>%APPDATA%\\FloppaShot</code> on Windows and <code>~/.config/floppa-shot</code> on Linux.</span></li>
<li><b>Several monitors</b><span>The capture covers the monitor the mouse is on, or choose All screens.</span></li>
</ul>
</div>"""
    page("/features/", "Features – Floppa Shot",
         "Print Screen, rectangle, window, full screen, freehand and all screens, pen, boxes, arrows, blur, zoom, copying the text, and screen recording to MP4 with sound",
         main, crumb="Features")


def replace_page():
    main = """<div class="wrap narrow prose">
<h1>Replace the Snipping Tool</h1>
<p class="lede">Floppa Shot can take over every job of the Windows Snipping Tool's screenshot part, in small steps you can each undo. You find all of them in the app under <b>Settings &gt; Make it your screenshot tool</b>.</p>
<h2>1. The keys</h2>
<p>As soon as Floppa Shot runs, Print Screen and Win+Shift+S open it instead of the Snipping Tool. It sees those two keys before Windows does and lets every other key through untouched. Each key can be switched off in <b>Settings &gt; Keys</b>.</p>
<p>Some Windows versions open their own capture screen before any app sees the key. If that happens, Floppa Shot closes it right away and opens its own capture instead (you can switch that off in the same place).</p>
<h2>2. Install and start with Windows</h2>
<p><b>Install</b> copies the app to <code>%LOCALAPPDATA%\\Programs\\Floppa Shot</code>, adds it to the Start menu and to <b>Installed apps</b> in Windows Settings, so it can be uninstalled like any other app. <b>Start with Windows</b> starts it quietly in the tray when you sign in, so the keys work right away. No admin rights needed.</p>
<h2>3. Windows' own Print Screen shortcut</h2>
<p>Windows 11 has its own setting that sends Print Screen to the Snipping Tool. Switching it off keeps Windows out of it, also at moments when Floppa Shot isn't running. It's the same switch as <b>Settings &gt; Accessibility &gt; Keyboard &gt; Use the Print screen key to open screen capture</b>.</p>
<h2>4. Remove the Snipping Tool app</h2>
<p>The Snipping Tool is a normal Store app that can be uninstalled for your user. Floppa Shot does it with one click, and shows a <b>Reinstall it</b> button afterwards that opens the official Snipping Tool page in the Microsoft Store, in case you ever want it back.</p>
<h2>5. Keep it removed</h2>
<p>Windows keeps a copy of the Snipping Tool for all users and quietly puts it back after updates. <b>Keep it removed</b> deletes that copy and marks the app as removed, the standard Windows way to stop it coming back (Windows asks for admin permission once). If it still turns up, Floppa Shot removes it again the next time it starts. Unticking it lets Windows bring the Snipping Tool back.</p>
<h2>Undoing it all</h2>
<ul class="ticks">
<li><b>Keys</b><span>Untick them in Settings, or quit Floppa Shot from its tray icon.</span></li>
<li><b>Install and start with Windows</b><span>Windows Settings &gt; Apps &gt; Installed apps &gt; Floppa Shot &gt; Uninstall. That also switches Windows' own Print Screen shortcut back on.</span></li>
<li><b>The Snipping Tool</b><span>Untick <b>Keep it removed</b>, then reinstall it from the Microsoft Store.</span></li>
</ul>
<p><a class="btn-dl" href="/download/">Download Floppa Shot</a></p>
</div>"""
    page("/replace-snipping-tool/", "Replace the Snipping Tool (Print Screen, Win+Shift+S) – Floppa Shot",
         "Make Print Screen and Win+Shift+S open Floppa Shot, start it with Windows and remove the Snipping Tool app. Each step is easy to undo.",
         main, crumb="Replace Snipping Tool")


def patch_notes():
    def item(x, first):
        vid = "v" + x["version"].replace(".", "-")
        return (f'<li id="{vid}"{" class=\"newest\"" if first else ""}><div class="ver">Version {e(x["version"])}'
                f'<small>{nice_date(x["date"]) if x.get("date") else ""}</small></div><p>{e(x["notes"])}</p></li>')
    main = f"""<div class="wrap narrow">
<h1>Patch notes</h1>
<p class="lede">Every version in plain language, newest first. The app updates itself, or get the newest version on the <a href="/download/">download page</a>; your tabs and settings stay.</p>
<ul class="notes">{"".join(item(x, i == 0) for i, x in enumerate(LOG))}</ul>
</div>"""
    page("/patch-notes/", "Patch notes – Floppa Shot",
         f"Every Floppa Shot version in plain language, newest first. The latest is version {VER} from {UPDATED}.",
         main, crumb="Patch notes")


def privacy():
    main = f"""<div class="wrap narrow prose">
<h1>Privacy</h1>
<p class="lede">Short version: your screenshots stay on your computer.</p>
<h2>The app</h2>
<p>Floppa Shot runs on your computer. Your screenshots are saved where you choose (Pictures\\Screenshots unless you change it) and copied to your clipboard; nothing is uploaded. Reading the text in a screenshot happens on your computer too (Windows' built-in text reader, or tesseract on Linux). Settings are in <code>%APPDATA%\\FloppaShot</code> on Windows and <code>~/.config/floppa-shot</code> on Linux. There is no telemetry and no crash reporting.</p>
<p>Screen recordings are saved only where you choose (Videos\\Screen Recordings unless you change it) and are never uploaded.</p>
<p>To make Print Screen, Win+Shift+S and Win+Shift+R work, the app watches for those keys. It doesn't record, store or send any key presses; every other key goes straight on to Windows.</p>
<p>The only time it goes online is the update check: once a day it downloads <code>version.json</code> from this website (and, when you choose to update, the new app file). Your IP address and the app version reach Cloudflare, which hosts this site. You can switch the check off in Settings.</p>
<h2>This website</h2>
<p>No cookies, no analytics, no ads, no tracking scripts. The site is hosted by Cloudflare Pages; Cloudflare processes your IP address to deliver the pages and protect them against attacks (<a href="https://www.cloudflare.com/privacypolicy/" rel="noopener">Cloudflare's privacy policy</a>). Fonts and pictures are served from this site itself.</p>
<h2>Contact</h2>
<p>Questions about privacy: see <a href="/contact/">Contact</a>. Responsible: KianFloppa, see the <a href="{IMPRINT}" rel="noopener">legal imprint</a>.</p>
</div>"""
    page("/privacy/", "Privacy policy – Floppa Shot",
         "Privacy policy of Floppa Shot and its website: no cookies, no tracking, your screenshots stay on your computer, and the update check can be switched off.",
         main, crumb="Privacy")


def legal():
    main = f"""<div class="wrap narrow prose">
<h1>Terms and legal</h1>
<h2>Legal imprint</h2>
<p>The legal imprint (Impressum) is here: <a href="{IMPRINT}" rel="noopener">{IMPRINT}</a>.</p>
<h2>License</h2>
<p>Floppa Shot is free and open source under the <a href="{GITHUB}/blob/main/LICENSE" rel="noopener">MIT license</a>: you may use, copy, change and share it; the license text has to stay with it. The only official download is on this site, so please share the link instead of the file. The fonts on this site are under the SIL Open Font License (<a href="/fonts/OFL-chakra-petch.txt">Chakra Petch</a>, <a href="/fonts/OFL-atkinson-hyperlegible.txt">Atkinson Hyperlegible</a>).</p>
<h2>Use</h2>
<p>Only take screenshots of things you're allowed to capture and share. Floppa Shot is given away for free; liability is limited as far as the law allows, which for a free gift under German law means intent and gross negligence (&sect; 521 BGB). Nothing here limits liability where the law doesn't allow it.</p>
<h2>Trademarks</h2>
<p>Floppa Shot is not affiliated with, endorsed by or connected to Microsoft. Windows, Snipping Tool and Microsoft Store are trademarks of Microsoft Corporation. Linux is a trademark of Linus Torvalds. Other names belong to their owners.</p>
</div>"""
    page("/legal/", "Terms – Floppa Shot",
         "Legal imprint, license, terms of use and trademark notes for Floppa Shot, the free and fast screenshot tool for Windows and Linux.",
         main, crumb="Terms")


def contact():
    main = f"""<div class="wrap narrow prose">
<h1>Contact</h1>
<p class="lede">Found a bug, have an idea, or a question?</p>
<ul class="ticks">
<li><b>Bugs and ideas</b><span><a href="{GITHUB}/issues" rel="noopener">GitHub issues</a> or the <a href="{DISCORD}" rel="noopener">Floppa Discord</a>.</span></li>
<li><b>Email, press and business</b><span>Through the <a href="{CONTACT}" rel="noopener">contact page</a>.</span></li>
</ul>
<h2>Please include</h2>
<ul class="ticks"><li><b>The Floppa Shot version</b><span>It's in Settings &gt; About and on the <a href="/patch-notes/">patch notes</a>.</span></li>
<li><b>Your system</b><span>Windows 10 or 11, or your Linux and desktop (X11 or Wayland), and how many monitors.</span></li>
<li><b>What happened</b><span>What you did, what you expected, and what happened instead.</span></li></ul>
</div>"""
    page("/contact/", "Contact – Floppa Shot",
         "Contact KianFloppa about Floppa Shot: GitHub issues and the Floppa Discord for bugs and ideas, the contact page for email, press and business.",
         main, crumb="Contact")


def not_found():
    main = """<div class="wrap narrow prose"><h1>Page not found</h1>
<p class="lede">This page doesn't exist (any more).</p>
<p><a class="btn-dl" href="/download/">Download Floppa Shot</a></p>
<p>Or see the <a href="/features/">features</a> or how to <a href="/replace-snipping-tool/">replace the Snipping Tool</a>.</p></div>"""
    page("/404/", "Page not found – Floppa Shot",
         "This page of the Floppa Shot website doesn't exist. Go to the download page, the features or the guide to replacing the Snipping Tool.",
         main, noindex=True)


def write(rel, data):
    p = OUT / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    b = data.encode("utf-8") if isinstance(data, str) else data
    if not p.exists() or p.read_bytes() != b:
        p.write_bytes(b)


def icons():
    from PIL import Image
    raw = (ROOT / "assets" / "icon256.rgba").read_bytes()
    src = Image.frombytes("RGBA", (256, 256), raw)
    for name, size in (("icon.png", 128), ("favicon.png", 48)):
        buf = io.BytesIO()
        src.resize((size, size), Image.LANCZOS).save(buf, "PNG")
        write(name, buf.getvalue())


def og_image():
    from fontTools.ttLib import TTFont
    from PIL import Image, ImageDraw, ImageFont

    def font(name, size):
        f = TTFont(str(OUT / "fonts" / name))
        f.flavor = None
        b = io.BytesIO()
        f.save(b)
        b.seek(0)
        return ImageFont.truetype(b, size)
    img = Image.new("RGB", (1200, 630), "#1a1d21")
    d = ImageDraw.Draw(img)
    d.rectangle([0, 0, 1200, 8], fill="#e06c4c")
    icon = Image.open(ROOT / "assets" / "icon512.png").convert("RGBA").resize((96, 96), Image.LANCZOS)
    img.paste(icon, (80, 92), icon)
    big = font("chakra-petch-latin-700-normal.woff2", 64)
    d.text((196, 104), "FLOPPA SHOT", font=big, fill="#eceef0")
    d.text((196 + d.textlength("FLOPPAD  ", font=big), 126), "", font=font("atkinson-hyperlegible-latin-400-normal.woff2", 32), fill="#a3abb4")
    head = font("chakra-petch-latin-700-normal.woff2", 76)
    d.text((80, 250), "Screenshots, minus", font=head, fill="#eceef0")
    d.text((80, 336), "the bloat.", font=head, fill="#eceef0")
    body = font("atkinson-hyperlegible-latin-400-normal.woff2", 34)
    d.text((80, 470), "Free and fast. No AI, no account. Windows and Linux.", font=body, fill="#a3abb4")
    d.text((80, 520), "floppashot.pages.dev", font=font("atkinson-hyperlegible-latin-700-normal.woff2", 34), fill="#f5a524")
    big_icon = Image.open(ROOT / "assets" / "icon512.png").convert("RGBA").resize((300, 300), Image.LANCZOS)
    img.paste(big_icon, (840, 200), big_icon)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    write("assets/og.png", buf.getvalue())


HEADERS = f"""# Security headers (same rules as the other KianFloppa sites: SECURITY.md in floppatreasure-site).
# The only script is the shared footer, so script-src stays 'self' only.
/*
  Strict-Transport-Security: max-age=31536000; includeSubDomains
  Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'; upgrade-insecure-requests
  X-Frame-Options: SAMEORIGIN
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), bluetooth=(), interest-cohort=(), browsing-topics=()
  Cross-Origin-Opener-Policy: same-origin-allow-popups
  X-Permitted-Cross-Domain-Policies: none

/version.json
  Cache-Control: no-cache, no-store, must-revalidate
  Access-Control-Allow-Origin: *
/{EXE}
  Cache-Control: no-cache
  Content-Type: application/vnd.microsoft.portable-executable
/{LIN}
  Cache-Control: no-cache
  Content-Type: application/octet-stream
  Content-Disposition: attachment; filename="{LIN}"
"""


def sitemap_and_more():
    lm_path = ROOT / "tools" / "site_lastmod.json"
    lm = json.loads(lm_path.read_text()) if lm_path.exists() else {}
    urls = []
    for path, htm in sorted(PAGES.items()):
        if path == "/404/":
            continue
        h = hashlib.sha256(htm.encode()).hexdigest()
        old = lm.get(path) or {}
        if old.get("hash") != h:
            lm[path] = {"hash": h, "date": TODAY.isoformat()}
        urls.append(f"<url><loc>{HOST}{path}</loc><lastmod>{lm[path]['date']}</lastmod></url>")
    lm_path.write_text(json.dumps(lm, indent=1, sort_keys=True) + "\n")
    write("sitemap.xml", '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + "\n".join(urls) + "\n</urlset>\n")
    write("robots.txt", f"User-agent: *\nAllow: /\nDisallow: /api/\n\nSitemap: {HOST}/sitemap.xml\n")
    write(INDEXNOW_KEY + ".txt", INDEXNOW_KEY)
    write(GOOGLE_FILE, "google-site-verification: " + GOOGLE_FILE)
    write("llms.txt", f"# Floppa Shot\n\n> {SHORT}\n\nVersion {VER}, updated {UPDATED}. Free and open source (MIT). Windows 10 and 11, and Linux.\n\n"
          f"- [Download]({HOST}/download/)\n- [Features]({HOST}/features/)\n- [Replace the Snipping Tool]({HOST}/replace-snipping-tool/)\n- [Patch notes]({HOST}/patch-notes/)\n- [Privacy policy]({HOST}/privacy/)\n- [Source code]({GITHUB})\n")
    write(".well-known/security.txt", f"Contact: {CONTACT}\nExpires: {(TODAY + datetime.timedelta(days=365)).isoformat()}T00:00:00.000Z\nPreferred-Languages: en, de\nCanonical: {HOST}/.well-known/security.txt\n")
    write("_headers", HEADERS)


def main():
    (OUT / "assets").mkdir(parents=True, exist_ok=True)
    write("assets/site.css", (SRC / "site.css").read_text(encoding="utf-8"))
    for f in ("kf-footer.css", "kf-footer.js"):
        write("assets/" + f, (SRC / f).read_text(encoding="utf-8"))
    icons()
    og_image()
    home(); download(); features(); replace_page(); patch_notes(); privacy(); legal(); contact(); not_found()
    for path, htm in PAGES.items():
        write("404.html" if path == "/404/" else (path.strip("/") + "/index.html" if path != "/" else "index.html"), htm)
    sitemap_and_more()
    print(f"site: {len(PAGES)} pages, version {VER}, Windows {SIZE}, Linux {LSIZE}")


if __name__ == "__main__":
    main()
