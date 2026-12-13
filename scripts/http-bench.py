#!/usr/bin/env python3
"""Bounded native HTTP benchmark against a disposable loopback catalog."""
import concurrent.futures, json, math, os, sys, time
from urllib.parse import urlencode,urlsplit
from urllib.request import Request,urlopen

origin=os.environ["APP_URL"].rstrip("/")
assert urlsplit(origin).hostname in {"127.0.0.1","localhost"}
queries=["Nebula-7B-chat-4200","Neubla","chat","multilingual semantic retrieval",""]
sorts=["relevance","relevance","relevance","relevance","published"]
n=80
def call(i):
    q=i%len(queries)
    url=origin+"/api/v1/search?"+urlencode({"q":queries[q],"sort":sorts[q],"limit":25,"architecture":"" if i%2 else "llama"})
    start=time.perf_counter()
    with urlopen(Request(url,headers={"Accept":"application/json"}),timeout=20) as response:
        body=json.load(response)
        assert "results" in body
    return 1000*(time.perf_counter()-start)
start=time.perf_counter()
with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
    values=sorted(pool.map(call,range(n)))
elapsed=time.perf_counter()-start
print(json.dumps({"requests":n,"concurrency":4,"seconds":elapsed,"rps":n/elapsed,
                 "p50_ms":values[math.ceil(n*.50)-1],"p95_ms":values[math.ceil(n*.95)-1],
                 "p99_ms":values[math.ceil(n*.99)-1],"cache":"first-page application cache not used (limit 25)"},indent=2))
