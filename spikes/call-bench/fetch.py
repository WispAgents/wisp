import json,urllib.request as u,urllib.parse as q,concurrent.futures as c,os
ds="pipecat-ai/smart-turn-data-v3.2-test"; base="https://datasets-server.huggingface.co/"
def get(x): return u.urlopen(u.Request(x,headers={"User-Agent":"generic-client"}),timeout=25).read()
print(get(base+"info?dataset="+q.quote(ds))[:600])
os.makedirs("turn",exist_ok=True); rows=[]
def page(o):
  try: return json.loads(get(base+f"rows?dataset={q.quote(ds)}&config=default&split=train&offset={o}&length=100"))["rows"]
  except Exception as e: print(o,e); return []
with c.ThreadPoolExecutor(4) as ex:
  for r in ex.map(page,range(0,2000,250)): rows+=r
print(len(rows),{k:(v if k!="audio" else "…") for k,v in rows[0]["row"].items()} if rows else "")
en=[r for r in rows if str(r["row"].get("language","")).startswith("en")][:160]
def one(r):
  try: f=f"turn/{r['row_idx']}_{int(r['row']['endpoint_bool'])}"; open(f,"wb").write(get(r["row"]["audio"][0]["src"])); return 1
  except Exception as e: return 0
with c.ThreadPoolExecutor(8) as ex: print("english",len(en),"saved",sum(ex.map(one,en)))
