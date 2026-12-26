import sys,json
n=0
for l in sys.stdin:
  m=json.loads(l); i=m.get("id"); r=None
  if m["method"]=="initialize": r={"protocolVersion":m["params"]["protocolVersion"],"capabilities":{"tools":{}},"serverInfo":{"name":"wisp","version":"1"}}
  elif m["method"]=="tools/list": r={"tools":[{"name":"hand_off","description":"Give a job to a helper agent in the user's folder. Returns at once; its result comes to you later as a [helper] message. To change a job under way, pass its helper name.","inputSchema":{"type":"object","properties":{"name":{"type":"string","description":"two or three words the user would know the job by"},"brief":{"type":"string"},"helper":{"type":"string"}},"required":["name","brief"]}}]}
  elif m["method"]=="tools/call":
    a=m["params"]["arguments"]; r={"content":[{"type":"text","text":f"Started: {a['name']}"}]}
  if i is not None: print(json.dumps({"jsonrpc":"2.0","id":i,"result":r or {}}),flush=True)
