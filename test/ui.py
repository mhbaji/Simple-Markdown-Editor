# Uji tampilan dan alur file dengan sisi Rust tiruan.
import subprocess, time, pathlib, sys
from playwright.sync_api import sync_playwright
root = pathlib.Path(__file__).resolve().parent.parent
sample = (root/"test/sample/contoh.md").read_text().replace("\n", "\r\n")
srv = subprocess.Popen(["node","node_modules/vite/bin/vite.js","preview","--port","4173","--strictPort"], cwd=root, stdout=subprocess.DEVNULL)
time.sleep(2)
mock = """
window.__log=[]; window.__fs={'C:\\\\d\\\\contoh.md':SAMPLE}; window.__answer=null;
let cbs={},n=0, listeners={};
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
window.__TAURI_INTERNALS__={
 metadata:{currentWindow:{label:'main'},currentWebview:{label:'main',windowLabel:'main'}},
 transformCallback(f){cbs[++n]=f;return n}, unregisterCallback(){},
 async invoke(cmd,a){ window.__log.push([cmd,a]);
  if(cmd==='plugin:event|listen'){listeners[a.event]=cbs[a.handler];return n}
  if(cmd==='startup_file') return 'C:\\\\d\\\\contoh.md';
  if(cmd==='read_file') return {content:window.__fs[a.path],mtime:1};
  if(cmd==='write_file'){ if(window.__changed && a.expected!==null) throw 'CHANGED'; window.__fs[a.path]=a.content; return 2}
  if(cmd==='read_image') return new TextEncoder().encode('<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect width="96" height="96" rx="16" fill="#0b57a4"/></svg>').buffer;
  if(cmd==='plugin:dialog|message') return window.__answer;
  return null; }
};
window.__emit=(e,p)=>listeners[e]({event:e,id:1,payload:p});
"""
import json
fails=[]
def check(name, ok):
    print(("OK   " if ok else "GAGAL"), name); ok or fails.append(name)
try:
  with sync_playwright() as p:
    b=p.chromium.launch(); pg=b.new_page(viewport={"width":1100,"height":720})
    errs=[]; pg.on("pageerror", lambda e: errs.append(str(e)))
    pg.add_init_script(mock.replace("SAMPLE", json.dumps(sample)))
    pg.goto("http://localhost:4173"); pg.wait_for_selector("#content h1")
    time.sleep(.5)
    check("buka dari argumen langsung mode baca", pg.evaluate("document.body.dataset.mode")=="read")
    check("skrip berbahaya tidak jalan", pg.evaluate("window.__xss")is None and pg.locator("#content script").count()==0)
    check("style penutup layar dibuang", pg.locator("#content div[style]").count()==0)
    check("perataan tabel tetap ada", pg.locator("#content td[style*=right]").count()==2)
    check("tautan javascript: tidak jadi tautan", pg.locator("#content a[href^=javascript]").count()==0)
    check("kotak centang tugas", pg.locator("#content input[type=checkbox][disabled]").count()==2)
    check("sorot kode", pg.locator("#content .hljs-keyword").count()>0)
    check("gambar lokal via blob", pg.evaluate("[...document.images].some(i=>i.src.startsWith('blob:')&&i.naturalWidth>0)"))
    check("front matter", pg.locator(".front-matter").count()==1)
    pg.screenshot(path="/tmp/read.png")
    pg.click("#content a[href='https://example.com']")
    check("tautan web ke peramban luar", pg.evaluate("__log.some(c=>c[0]==='plugin:opener|open_url')"))
    pg.keyboard.press("Control+2"); pg.click("#btn-toc"); pg.click("#btn-theme")
    pg.click(".cm-content"); pg.keyboard.press("Control+End"); pg.keyboard.type("\nbaris baru")
    time.sleep(.4)
    check("tanda belum disimpan", pg.inner_text("#filename").startswith("•"))
    pg.screenshot(path="/tmp/split.png")
    pg.keyboard.press("Control+z"); pg.keyboard.press("Control+z"); time.sleep(.3)
    check("undo sampai asli = bersih", not pg.inner_text("#filename").startswith("•"))
    pg.keyboard.type("X"); pg.keyboard.press("Control+s"); time.sleep(.3)
    saved=pg.evaluate("__fs['C:\\\\d\\\\contoh.md']")
    check("simpan mempertahankan CRLF", saved.count("\r\n")>10 and saved.count("\n")==saved.count("\r\n"))
    pg.keyboard.type("Y"); pg.evaluate("window.__changed=true; window.__answer='Batal'")
    before=saved; pg.keyboard.press("Control+s"); time.sleep(.3)
    check("file berubah di luar: batal tidak menimpa", pg.evaluate("__fs['C:\\\\d\\\\contoh.md']")==before)
    pg.evaluate("window.__answer='Timpa'"); pg.keyboard.press("Control+s"); time.sleep(.3)
    check("file berubah di luar: timpa", pg.evaluate("__fs['C:\\\\d\\\\contoh.md']")!=before)
    pg.keyboard.type("Z"); pg.evaluate("window.__answer='Batal'"); pg.click("#btn-new"); time.sleep(.3)
    check("baru + batal: isi tetap", pg.locator("#content h1").count()==1)
    pg.evaluate("window.__answer='Buang'"); pg.click("#btn-new"); time.sleep(.3)
    check("baru + buang: kosong", pg.locator("#content h1").count()==0)
    pg.evaluate("__log.length=0; __emit('tauri://drag-drop',{paths:['C:\\\\d\\\\contoh.md'],position:{x:0,y:0}})"); time.sleep(.5)
    check("seret-lepas membuka file", pg.locator("#content h1").count()==1)
    pg.keyboard.press("Control+3"); pg.click(".cm-content"); pg.keyboard.type("q"); time.sleep(.3)
    reads=pg.evaluate("__log.filter(c=>c[0]==='read_image').length")
    check("gambar tidak dibaca ulang saat mengetik", reads==1)
    pg.evaluate("__log.length=0; __answer='Batal'; __emit('tauri://close-requested')"); time.sleep(.3)
    check("tutup + batal: jendela tetap", not pg.evaluate("__log.some(c=>c[0]==='plugin:window|destroy')"))
    pg.evaluate("__answer='Buang'; __emit('tauri://close-requested')"); time.sleep(.3)
    check("tutup + buang: jendela ditutup", pg.evaluate("__log.some(c=>c[0]==='plugin:window|destroy')"))
    check("tanpa error halaman", not errs); errs and print(errs)
    b.close()
finally: srv.terminate()
sys.exit(1 if fails else 0)
