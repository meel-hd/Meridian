#!/usr/bin/env python3
"""Native HTTP smoke test for a disposable, fixture-seeded app. Never run on production."""
import http.cookiejar, json, os, re, sys
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener, HTTPCookieProcessor

class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

origin=os.environ["APP_URL"].rstrip("/")
assert urlsplit(origin).hostname in {"127.0.0.1","localhost"}
client=build_opener(HTTPCookieProcessor(http.cookiejar.CookieJar()), NoRedirect())
def run(path,data=None,want=200,raw=None,content_type=None):
    headers={"Origin":origin} if data is not None or raw is not None else {}
    if content_type:
        headers["Content-Type"]=content_type
    req=Request(origin+path,data=raw if raw is not None else (urlencode(data).encode() if data is not None else None),
                headers=headers)
    try:
        out=client.open(req,timeout=10)
    except HTTPError as e:
        out=e
    body=out.read().decode("utf8","replace")
    if out.code not in ((want,) if isinstance(want,int) else want):
        print(path,out.code,out.headers,body[:1300],file=sys.stderr)
        raise AssertionError(f"{path}: {out.code} not {want}")
    print(f"{out.code} {path}")
    return body,out.headers

def getjson(path):
    return json.loads(run(path)[0])

def csrf(html):
    m=re.search(r'name="_token" value="([^"]+)"',html)
    if m:
        return m.group(1)
    raise AssertionError("CSRF token missing from SSR form")

run("/healthz")
assert "Cedar 8B" in run("/")[0]
assert "Cedar 8B" in run("/search?q=cedra")[0]
assert "Cedar 8B" in run("/models/1")[0]
assert "synthetic integration fixture" in run("/models/1")[0]
assert "example/cedar" in run("/models/1")[0]
assert "Cedar 8B" in run("/publishers/Meridian%20Labs")[0]
assert "/models/1" in run("/sitemaps/0.xml")[0]
assert getjson("/api/v1/search?q=Cedar&format=gguf")["results"][0]["name"]=="Cedar 8B"
assert getjson("/api/v1/models/1/revisions")["results"][0]["revision"].endswith("4567")
assert getjson("/api/v1/models/1/torrents")["results"]==[]
assert urlsplit(run("/admin",want=(302,303))[1]["location"]).path == "/admin/login"
assert urlsplit(run("/admin?section=pending",want=(302,303))[1]["location"]).path == "/admin/login"
run("/torrents/1.torrent",want=404)
run("/admin/actions",{"action":"approve","id":"1"},want=(302,303,403,419))
token=csrf(run("/admin/login")[0])
assert run("/admin/login",{"_token":token,"username":"smoke-admin","password":os.environ["SMOKE_ADMIN_PASSWORD"]},want=(302,303))[1]["location"].endswith("/admin")
sections=("overview","providers","jobs","pending","published","reports","models","audit")
def admin_panel(path,expected):
    html=run(path)[0]
    panels=re.findall(r'<section id="([^"]+)" class="mi-content-panel" aria-labelledby="admin-section-heading"',html)
    assert panels==[expected], (path,panels)
    return html

overview=admin_panel("/admin","overview")
assert "Cedar test torrent" not in overview
admin_panel("/admin?section=unknown","overview")
for section in sections:
    admin_panel("/admin?section="+section,section)
pending=admin_panel("/admin?section=pending","pending")
assert "Cedar test torrent" in pending
token=csrf(pending)
assert run("/admin/actions",{"_token":token,"action":"approve","id":"1"},want=(302,303))[1]["location"].endswith("/admin?section=pending")
assert "Cedar test torrent" not in admin_panel("/admin?section=pending","pending")
assert getjson("/api/v1/models/1/torrents")["results"][0]["state"]=="approved"
assert "application/x-bittorrent" in run("/torrents/1.torrent")[1]["Content-Type"]
published=admin_panel("/admin?section=published","published")
assert "Cedar test torrent" in published
token=csrf(published)
assert run("/admin/actions",{"_token":token,"action":"remove","id":"1"},want=(302,303))[1]["location"].endswith("/admin?section=published")
assert getjson("/api/v1/models/1/torrents")["results"]==[]
run("/torrents/1.torrent",want=404)
token=csrf(run("/admin")[0])
run("/admin/logout",{"_token":token},want=(302,303))
run("/admin",want=(302,303))
submit_token=csrf(run("/submit")[0])
report_token=csrf(run("/report")[0])
run("/report",{"_token":report_token,"torrent_id":"1","reason":"Disposable abuse prevention check"},want=503)
import hashlib
payload=b"locally generated fixture"
info=b"d6:lengthi"+str(len(payload)).encode()+b"e4:name12:fixture.gguf12:piece lengthi16384e6:pieces20:"+hashlib.sha1(payload).digest()+b"e"
torrent=b"d4:info"+info+b"e"
boundary=b"MeridianLocalSmoke"
parts=[]
for key,value in {"_token":submit_token,"source_url":"https://huggingface.co/example/cedar",
                  "revision":"0123456789abcdef0123456789abcdef01234567",
                  "license_confirmed":"on","seed_confirmed":"on"}.items():
    parts.append(b"--"+boundary+b'\r\nContent-Disposition: form-data; name="'+key.encode()+b'"\r\n\r\n'+value.encode()+b"\r\n")
parts.append(b"--"+boundary+b'\r\nContent-Disposition: form-data; name="torrent"; filename="fixture.torrent"\r\nContent-Type: application/x-bittorrent\r\n\r\n'+torrent+b"\r\n--"+boundary+b"--\r\n")
run("/submit",raw=b"".join(parts),content_type="multipart/form-data; boundary="+boundary.decode(),want=503)
print("Native smoke passed")
