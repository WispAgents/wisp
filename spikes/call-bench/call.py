import subprocess,json,time,sys,os,re
model=sys.argv[1]; root=os.getcwd()
env={k:v for k,v in os.environ.items() if not k.startswith(("WISP_","CLAUDE"))}
sysm="""You are on a live voice call with the user, a software engineer. You are the one on the phone, not the one doing the work.
Put the words to speak in <say>...</say>, first in every reply: one or two short plain sentences, one question at most. Never speak code, paths, lists or links; say it's on their screen. Text outside <say> is only shown.
You must always be free to answer. Any job that reads, changes or runs something goes to a helper with hand_off, at once; say so in a few words and end your turn. Answer from what you know when no work is needed. Never wait for a helper.
Lines starting [helper] come from helpers, not the user. Tell the user only what matters: a result, a surprise, a decision they must make. If it isn't worth saying aloud, reply with no <say>.
What the user says is transcribed speech: allow for misheard names, and ask if it's unclear."""
cfg=json.dumps({"mcpServers":{"wisp":{"command":sys.executable,"args":["-I",root+"/s/mcp.py"]}}})
p=subprocess.Popen(["claude","-p","--model",model,"--input-format","stream-json","--output-format","stream-json","--include-partial-messages","--verbose","--strict-mcp-config","--mcp-config",cfg,"--tools","","--allowedTools","mcp__wisp__hand_off","--append-system-prompt",sysm],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,cwd=root+"/work",env=env)
for q in ["Hey. Can you make the login limit count per account too, and run the tests?","While that's going, what's the point of counting per account?","Oh and also find out why the list query is slow.","How's it going?","[helper login limit] Reading src/auth/limit.ts","[helper login limit] Done. Counts per account and address in src/auth/limit.ts. 34 tests pass, 1 fails: reset clears only the address counter. Fixing it needs a decision: should a password reset clear both counters?","Yeah, both."]:
  t=time.time(); p.stdin.write(json.dumps({"type":"user","message":{"role":"user","content":q}})+"\n"); p.stdin.flush()
  buf="";fs=None;tools=[]
  for line in p.stdout:
    m=json.loads(line)
    if m["type"]=="stream_event":
      d=m["event"].get("delta",{})
      if d.get("type")=="text_delta":
        buf+=d["text"]
        if not fs and re.search(r"<say>.*?([.!?]\s|</say>)",buf,re.S): fs=time.time()-t
    if m["type"]=="assistant": tools+=[(c["name"][-8:],c["input"].get("name"),c["input"].get("helper")) for c in m["message"]["content"] if c["type"]=="tool_use"]
    if m["type"]=="result": break
  print(f"{model[7:]} | {q[:44]!r} | first words {fs and round(fs,1)}s, free again {time.time()-t:.1f}s | {tools} | {re.findall(r'<say>(.*?)</say>',buf,re.S)}",flush=True)
p.stdin.close();p.terminate()
