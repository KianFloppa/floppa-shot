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


# Platform icons in the download buttons (2026-12-22, Kian's pick): Windows (Devicon, MIT), Tux (Simple Icons, CC0). Styled by svg.osi in site.css.
WIN_SVG = '<svg class="osi" viewBox="0 0 128 128" aria-hidden="true"><path d="M67.328 67.331h60.669V128H67.328zm-67.325 0h60.669V128H.003zM67.328 0h60.669v60.669H67.328zM.003 0h60.669v60.669H.003z"/></svg>'
TUX_SVG = '<svg class="osi" viewBox="0 0 24 24" aria-hidden="true"><path d="M12.504 0c-.155 0-.315.008-.48.021-4.226.333-3.105 4.807-3.17 6.298-.076 1.092-.3 1.953-1.05 3.02-.885 1.051-2.127 2.75-2.716 4.521-.278.832-.41 1.684-.287 2.489a.424.424 0 00-.11.135c-.26.268-.45.6-.663.839-.199.199-.485.267-.797.4-.313.136-.658.269-.864.68-.09.189-.136.394-.132.602 0 .199.027.4.055.536.058.399.116.728.04.97-.249.68-.28 1.145-.106 1.484.174.334.535.47.94.601.81.2 1.91.135 2.774.6.926.466 1.866.67 2.616.47.526-.116.97-.464 1.208-.946.587-.003 1.23-.269 2.26-.334.699-.058 1.574.267 2.577.2.025.134.063.198.114.333l.003.003c.391.778 1.113 1.132 1.884 1.071.771-.06 1.592-.536 2.257-1.306.631-.765 1.683-1.084 2.378-1.503.348-.199.629-.469.649-.853.023-.4-.2-.811-.714-1.376v-.097l-.003-.003c-.17-.2-.25-.535-.338-.926-.085-.401-.182-.786-.492-1.046h-.003c-.059-.054-.123-.067-.188-.135a.357.357 0 00-.19-.064c.431-1.278.264-2.55-.173-3.694-.533-1.41-1.465-2.638-2.175-3.483-.796-1.005-1.576-1.957-1.56-3.368.026-2.152.236-6.133-3.544-6.139zm.529 3.405h.013c.213 0 .396.062.584.198.19.135.33.332.438.533.105.259.158.459.166.724 0-.02.006-.04.006-.06v.105a.086.086 0 01-.004-.021l-.004-.024a1.807 1.807 0 01-.15.706.953.953 0 01-.213.335.71.71 0 00-.088-.042c-.104-.045-.198-.064-.284-.133a1.312 1.312 0 00-.22-.066c.05-.06.146-.133.183-.198.053-.128.082-.264.088-.402v-.02a1.21 1.21 0 00-.061-.4c-.045-.134-.101-.2-.183-.333-.084-.066-.167-.132-.267-.132h-.016c-.093 0-.176.03-.262.132a.8.8 0 00-.205.334 1.18 1.18 0 00-.09.4v.019c.002.089.008.179.02.267-.193-.067-.438-.135-.607-.202a1.635 1.635 0 01-.018-.2v-.02a1.772 1.772 0 01.15-.768c.082-.22.232-.406.43-.533a.985.985 0 01.594-.2zm-2.962.059h.036c.142 0 .27.048.399.135.146.129.264.288.344.465.09.199.14.4.153.667v.004c.007.134.006.2-.002.266v.08c-.03.007-.056.018-.083.024-.152.055-.274.135-.393.2.012-.09.013-.18.003-.267v-.015c-.012-.133-.04-.2-.082-.333a.613.613 0 00-.166-.267.248.248 0 00-.183-.064h-.021c-.071.006-.13.04-.186.132a.552.552 0 00-.12.27.944.944 0 00-.023.33v.015c.012.135.037.2.08.334.046.134.098.2.166.268.01.009.02.018.034.024-.07.057-.117.07-.176.136a.304.304 0 01-.131.068 2.62 2.62 0 01-.275-.402 1.772 1.772 0 01-.155-.667 1.759 1.759 0 01.08-.668 1.43 1.43 0 01.283-.535c.128-.133.26-.2.418-.2zm1.37 1.706c.332 0 .733.065 1.216.399.293.2.523.269 1.052.468h.003c.255.136.405.266.478.399v-.131a.571.571 0 01.016.47c-.123.31-.516.643-1.063.842v.002c-.268.135-.501.333-.775.465-.276.135-.588.292-1.012.267a1.139 1.139 0 01-.448-.067 3.566 3.566 0 01-.322-.198c-.195-.135-.363-.332-.612-.465v-.005h-.005c-.4-.246-.616-.512-.686-.71-.07-.268-.005-.47.193-.6.224-.135.38-.271.483-.336.104-.074.143-.102.176-.131h.002v-.003c.169-.202.436-.47.839-.601.139-.036.294-.065.466-.065zm2.8 2.142c.358 1.417 1.196 3.475 1.735 4.473.286.534.855 1.659 1.102 3.024.156-.005.33.018.513.064.646-1.671-.546-3.467-1.089-3.966-.22-.2-.232-.335-.123-.335.59.534 1.365 1.572 1.646 2.757.13.535.16 1.104.021 1.67.067.028.135.06.205.067 1.032.534 1.413.938 1.23 1.537v-.043c-.06-.003-.12 0-.18 0h-.016c.151-.467-.182-.825-1.065-1.224-.915-.4-1.646-.336-1.77.465-.008.043-.013.066-.018.135-.068.023-.139.053-.209.064-.43.268-.662.669-.793 1.187-.13.533-.17 1.156-.205 1.869v.003c-.02.334-.17.838-.319 1.35-1.5 1.072-3.58 1.538-5.348.334a2.645 2.645 0 00-.402-.533 1.45 1.45 0 00-.275-.333c.182 0 .338-.03.465-.067a.615.615 0 00.314-.334c.108-.267 0-.697-.345-1.163-.345-.467-.931-.995-1.788-1.521-.63-.4-.986-.87-1.15-1.396-.165-.534-.143-1.085-.015-1.645.245-1.07.873-2.11 1.274-2.763.107-.065.037.135-.408.974-.396.751-1.14 2.497-.122 3.854a8.123 8.123 0 01.647-2.876c.564-1.278 1.743-3.504 1.836-5.268.048.036.217.135.289.202.218.133.38.333.59.465.21.201.477.335.876.335.039.003.075.006.11.006.412 0 .73-.134.997-.268.29-.134.52-.334.74-.4h.005c.467-.135.835-.402 1.044-.7zm2.185 8.958c.037.6.343 1.245.882 1.377.588.134 1.434-.333 1.791-.765l.211-.01c.315-.007.577.01.847.268l.003.003c.208.199.305.53.391.876.085.4.154.78.409 1.066.486.527.645.906.636 1.14l.003-.007v.018l-.003-.012c-.015.262-.185.396-.498.595-.63.401-1.746.712-2.457 1.57-.618.737-1.37 1.14-2.036 1.191-.664.053-1.237-.2-1.574-.898l-.005-.003c-.21-.4-.12-1.025.056-1.69.176-.668.428-1.344.463-1.897.037-.714.076-1.335.195-1.814.12-.465.308-.797.641-.984l.045-.022zm-10.814.049h.01c.053 0 .105.005.157.014.376.055.706.333 1.023.752l.91 1.664.003.003c.243.533.754 1.064 1.189 1.637.434.598.77 1.131.729 1.57v.006c-.057.744-.48 1.148-1.125 1.294-.645.135-1.52.002-2.395-.464-.968-.536-2.118-.469-2.857-.602-.369-.066-.61-.2-.723-.4-.11-.2-.113-.602.123-1.23v-.004l.002-.003c.117-.334.03-.752-.027-1.118-.055-.401-.083-.71.043-.94.16-.334.396-.4.69-.533.294-.135.64-.202.915-.47h.002v-.002c.256-.268.445-.601.668-.838.19-.201.38-.336.663-.336zm7.159-9.074c-.435.201-.945.535-1.488.535-.542 0-.97-.267-1.28-.466-.154-.134-.28-.268-.373-.335-.164-.134-.144-.333-.074-.333.109.016.129.134.199.2.096.066.215.2.36.333.292.2.68.467 1.167.467.485 0 1.053-.267 1.398-.466.195-.135.445-.334.648-.467.156-.136.149-.267.279-.267.128.016.034.134-.147.332a8.097 8.097 0 01-.69.468zm-1.082-1.583V5.64c-.006-.02.013-.042.029-.05.074-.043.18-.027.26.004.063 0 .16.067.15.135-.006.049-.085.066-.135.066-.055 0-.092-.043-.141-.068-.052-.018-.146-.008-.163-.065zm-.551 0c-.02.058-.113.049-.166.066-.047.025-.086.068-.14.068-.05 0-.13-.02-.136-.068-.01-.066.088-.133.15-.133.08-.031.184-.047.259-.005.019.009.036.03.03.05v.02h.003z"/></svg>'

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
<script src="/assets/kf-footer.js?v={asset_v('kf-footer.js')}" defer></script>
<script src="/now/count.js" defer></script>"""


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
<a class="btn-dl" href="/{EXE}" download>{WIN_SVG}Download for Windows</a>
<p class="meta">{EXE}, {SIZE}. Windows 10 and 11, 64-bit. Runs as it is; <b>Install</b> in its settings adds it to the Start menu.</p></div>
<div class="dl-card"><h2>Linux</h2>
<a class="btn-dl" href="/{LIN}" download>{TUX_SVG}Download for Linux</a>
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
<p>No cookies, no ads. The site is hosted by Cloudflare Pages; Cloudflare processes your IP address to deliver the pages and protect them against attacks (<a href="https://www.cloudflare.com/privacypolicy/" rel="noopener">Cloudflare's privacy policy</a>). Fonts and pictures are served from this site itself.</p>
<p>Live visitor counter: while a page is open, it keeps a connection to our counter, which holds your country (as Cloudflare reports it) and the page you are on, only in memory. To count each device once per day, a one-way code is made from your IP address, your browser name and a random value that changes every day; the codes are deleted every day at midnight UTC. Kept are only totals: visits per country and day for 30 days, and the most people online at once. No IP address, cookie or identifier is stored. Legal basis: Art. 6(1)(f) GDPR (visitor statistics without personal profiles); you can object under Art. 21 GDPR.</p>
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
