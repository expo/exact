import functools
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
from threading import Thread

from playwright.sync_api import sync_playwright

site, dest = (Path(v).resolve() for v in sys.argv[1:])
assert (site / "index.html").is_file()
dest.mkdir()
class Static(SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass

measure = """() => {
  const menu=document.querySelector('[role=menu]'), scroller=document.querySelector('[data-testid=scroller]');
  const clip=scroller.getBoundingClientRect();
  const box=({x,y,width,height})=>[x,y,width,height];
  const items=Array.from(menu.querySelectorAll('[role=menuitem]'),item=>{
    const r=item.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;
    return {name:item.textContent,focused:item===document.activeElement,bounds:box(r),center:[x,y],
      full:r.height>0&&r.top>=clip.top&&r.bottom<=clip.bottom,
      receivesCenter:r.height>0&&item.contains(document.elementFromPoint(x,y))};
  });
  return {focus:document.activeElement.textContent,open:menu.matches(':popover-open'),top:scroller.scrollTop,
    port:box(clip),items,command:document.querySelector('[data-testid=command]').textContent};
}"""
stable = """async () => {
   let s=document.querySelector('[data-testid=scroller]'),last=s.scrollTop,frames=0;
   const start=performance.now();
   while(frames<5){
       await new Promise(requestAnimationFrame);
       frames=s.scrollTop===last ? frames+1 : 0;
       last=s.scrollTop;
       if(performance.now()-start>2000)throw Error('Scroll still moving');
   }
}"""
server=ThreadingHTTPServer(("127.0.0.1",0), functools.partial(Static,directory=str(site)))
url=f"http://127.0.0.1:{server.server_port}/"
Thread(target=server.serve_forever,daemon=True).start()
logs={}
try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path="/usr/bin/chromium",headless=True)
        try:
            def visit(name,keys,tap=None):
                page=browser.new_page(viewport={"width":408,"height":490},device_scale_factor=1,color_scheme="light")
                errors=[]
                page.on("pageerror",lambda err: errors.append(str(err)))
                page.route("**/*",lambda route: route.continue_() if route.request.url.startswith(url) else route.abort())
                page.goto(url)
                page.locator("[data-testid=invoker]").focus()
                page.keyboard.press("ArrowDown")
                page.wait_for_function("""() => document.activeElement?.matches('[role=menuitem]')""")
                reads=logs[name]={"errors":errors,"keys":keys,"states":[]}
                def read(step):
                    early=page.evaluate(measure)
                    page.evaluate(stable)
                    settled=page.evaluate(measure)
                    reads["states"].append({"step":step,"first":early,"settled":settled})
                    return settled
                start=read("Open menu")
                assert start["open"] and start["focus"]=="Save"
                assert any(i["name"]=="Print" and not i["full"] for i in start["items"])
                if name=="Page Down then Enter": page.screenshot(path=dest/"open.png")
                for k in keys:
                    if k=="Wheel to the top":
                        x,y,w,h=page.evaluate(measure)["port"]
                        page.mouse.move(x+w/2,y+h/2)
                        page.mouse.wheel(0,-2000)
                        page.wait_for_function("""() => document.querySelector('[data-testid=scroller]').scrollTop===0""")
                    else:
                        page.keyboard.press(k)
                    state=read(k)
                label=name.replace(" ","-").lower()
                page.screenshot(path=dest/f"{label}.png")
                if tap:
                    item=next(i for i in state["items"] if i["name"]==tap)
                    reads["pointer"]=item
                    if not item["receivesCenter"]:
                        reads["stop"]="The point is outside the requested row’s visible part."
                        page.close()
                        return
                    page.mouse.click(*item["center"])
                    action=f"Click {tap}"
                else:
                    page.keyboard.press("Enter")
                    action="Enter"
                read(action)
                page.screenshot(path=dest/f"{label}-result.png")
                assert not errors,errors
                page.close()

            visit("Page Down then Enter",["PageDown"])
            visit("Repeat at bottom",["PageDown","PageDown"])
            visit("Page Up then Enter",["End","PageUp"])
            visit("Pointer after Page Down",["PageDown"],"Quote")
            visit("Up from last",["PageDown","ArrowUp"])
            visit("Repeat after scrolling away",["End","Wheel to the top","PageDown"])
            visit("Arrow Down wraps",["End","ArrowDown"])
            visit("Arrow Up wraps",["Home","ArrowUp"])
            visit("Move without pressing",["End","Home","ArrowDown"])
            visit("End followed by Up",["End","ArrowUp"])
        finally:
            browser.close()
finally:
    server.shutdown()
    server.server_close()
    (dest/"what-happened.json").write_text(json.dumps(logs,indent=2))
