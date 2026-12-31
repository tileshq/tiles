"""Scripted model on the loopback: Anthropic messages and OpenAI responses.
The user's words choose the turn: a prompt holding 'chart <intent>' makes one
tiles_chart call with intents/<intent>.json and then a reply that repeats the
tool result's block lines in a tiles fence; 'twice' repeats the block twice;
'long <n>' adds n lines after it; 'twocharts' makes two charts in one turn."""
import http.server, json, os, re, threading, time
PACE=0.045
class Model:
    def __init__(self, intents, log):
        self.intents, self.log = intents, open(log,"a",buffering=1)
        m=self
        class H(http.server.BaseHTTPRequestHandler):
            protocol_version="HTTP/1.1"
            def log_message(self,*a): pass
            def plain(self,code,obj):
                b=json.dumps(obj).encode(); self.send_response(code)
                self.send_header("content-type","application/json"); self.send_header("content-length",str(len(b))); self.end_headers()
                if self.command!="HEAD": self.wfile.write(b)
            def do_HEAD(self): self.plain(200,{})
            def do_GET(self):
                m.rec(p=self.path,m="GET")
                if self.path.startswith("/v1/models"): return self.plain(200,{"models":[],"data":[],"object":"list"})
                self.plain(404,{"error":{"message":"none"}})
            def do_POST(self):
                raw=self.rfile.read(int(self.headers.get("content-length") or 0))
                p=self.path.split("?")[0]
                if p.endswith("/responses"): return m.responses(self,json.loads(raw))
                if p.endswith("/chat/completions"): return m.chat(self,json.loads(raw))
                if p.endswith("/v1/messages"): return m.messages(self,json.loads(raw))
                m.rec(p=self.path,m="POST")
                if "count_tokens" in p: return self.plain(200,{"input_tokens":100})
                self.plain(404,{"error":{"message":"none"}})
        self.srv=http.server.ThreadingHTTPServer(("127.0.0.1",0),H)
        self.port=self.srv.server_address[1]
        threading.Thread(target=self.srv.serve_forever,daemon=True).start()
    def rec(self,**k): self.log.write(json.dumps(dict(t=round(time.time(),3),**k))+"\n")
    def intent(self,name):
        base,_,n=name.partition("#")
        j=json.load(open(os.path.join(self.intents,base+".json")))
        if n: j["title"]+=", take "+n
        return j
    # the plan: prompt words -> list of intents, reply shape
    def plan(self,prompt):
        names=re.findall(r"chart ([a-z0-9#-]+)",prompt)
        g=re.search(r"long (\d+)",prompt); 
        return names,(int(g[1]) if g else 2),("twice" in prompt),("nofence" in prompt)
    def reply(self,outs,n,twice,nofence):
        lines=["Here is the chart of weekly signups from W1 to W6. The count starts at 120 in the first week and climbs to 180 in the second, then falls back to 150 in the third week before the biggest jump of the six, to 240 in the fourth. The fifth week dips again to 210, and the sixth sets the high mark at 260, a little more than twice where the series began.",
               "",
               "Read it as a climb with two small pauses rather than as a straight line: each dip is smaller than the rise before it, so every low week is still higher than the low week before it, which is the pattern a healthy channel mix tends to show over a short stretch like this one."]
        for o in outs:
            b=[l for l in o.splitlines() if l.startswith("[tile:")]
            for _ in range(2 if twice else 1):
                if b: lines+=([""] if nofence else ["","```tiles"])+b+([""] if nofence else ["```",""])
        if not any("[tile:" in l for l in lines): lines+=["",("The card is above." )]
        lines+=["Signups more than doubled from 120 in W1 to 260 in W6. The dips in W3 and W5 did not break the climb."]
        return "\n".join(lines)
    def prose(self):
        p=["Weekly signups are a simple number, but they carry a lot of the story of a product. When the count rises week after week, it usually means that more people hear about the product, that the first page they land on explains it well, and that the sign-up form does not get in their way.",
           "A single good week proves little. A launch post, a mention in a newsletter or a holiday can lift one week and leave the next one flat, so it is better to look at several weeks together and to ask whether the low weeks are also getting higher.",
           "It also helps to split the count by where people came from. Paid channels can be turned up and down, while word of mouth and search grow more slowly but tend to last, and a team that knows the mix can plan its spending with more care.",
           "Dips are worth a look as well. A drop after a strong week is often just the launch effect fading, but a drop that lasts can point to a broken link, a slow page or a change in pricing that put people off.",
           "Finally, signups are only the first step. The weeks that matter most are the ones whose new users come back, so the signup count reads best next to a measure of who is still active a week or a month later.",
           "In short, read the trend rather than the single week, split it by source, look into lasting dips, and pair it with retention before drawing a firm conclusion."]
        return "\n\n".join(p)+"\n"
    def said(self,user):
        if "prose" in user: return self.prose()
        if "lines40" in user: return "Forty lines.\n"+"\n".join("Line %d of forty in a plain reply."%i for i in range(1,41))+"\n"
        return "Said." if "markers" not in user else "Here are rows.\n\n```tiles\n"+"\n".join("[tile:abc123 %02d/06]"%i for i in range(1,7))+"\n```\n\nSaid."
    # ---- OpenAI responses
    def responses(self,h,body):
        items=body.get("input",[]); user=""; calls=[]; outs={}
        for it in items:
            if it.get("type","message")=="message" and it.get("role")=="user":
                t=" ".join(c.get("text","") for c in it["content"] if isinstance(c,dict)) if isinstance(it["content"],list) else it["content"]
                if "chart " in t or "say " in t: user=t; calls=[]; outs={}
            if it.get("type") in("function_call","tool_search_call"): calls.append(it)
            if it.get("type") in("function_call_output","tool_search_output"): outs[it.get("call_id")]=it
        tools=body.get("tools",[]); flat=[]
        for t in tools:
            if t.get("type")=="namespace": flat+=[(t["name"],x["name"]) for x in t.get("tools",[])]
            else: flat.append((None,t.get("name") or t.get("type")))
        names,n,twice,nofence=self.plan(user)
        fc=[c for c in calls if "tiles_chart" in c.get("name","") or (c.get("name")=="chart" and "tiles" in (c.get("namespace") or ""))]
        out=[]
        if len(fc)<len(names):
            tc=next((f for f in flat if f[1].endswith("tiles_chart") or (f[1]=="chart" and f[0] and "tiles" in f[0])),None)
            if tc or not any(f[1]=="tool_search" for f in flat) or any(c.get("type")=="tool_search_call" for c in calls):
                tc=tc or ("mcp__tiles__","tiles_chart")
                it=dict(type="function_call",id="fc_%d"%time.time_ns(),call_id="call_%d"%time.time_ns(),name=tc[1],arguments=json.dumps(self.intent(names[len(fc)])),status="completed")
                if tc[0]: it["namespace"]=tc[0]
                out=[it]
            else:
                out=[dict(type="tool_search_call",id="ts_%d"%time.time_ns(),call_id="call_%d"%time.time_ns(),status="completed",execution="client",arguments={"query":"tiles chart","limit":5})]
        else:
            texts=[]
            for c in fc:
                o=outs.get(c["call_id"],{}).get("output","")
                texts.append(o if isinstance(o,str) else "\n".join(x.get("text","") for x in o if isinstance(x,dict)))
            out=[("text",self.reply(texts,n,twice,nofence) if names else self.said(user))]
        self.rec(p="responses",flat=flat,user=user[:200],model=body.get("model"),out=[o if isinstance(o,tuple) else (o["type"],o.get("name")) for o in out],results=[json.dumps(o)[:1800] for o in outs.values()])
        h.send_response(200); h.send_header("content-type","text/event-stream"); h.send_header("connection","close"); h.end_headers()
        def ev(t,**k):
            h.wfile.write(("event: %s\ndata: %s\n\n"%(t,json.dumps(dict(type=t,**k)))).encode()); h.wfile.flush()
        rid="resp_%d"%time.time_ns(); done=[]
        try:
            ev("response.created",response=dict(id=rid,object="response",status="in_progress",output=[]))
            for i,o in enumerate(out):
                if isinstance(o,tuple):
                    it=dict(type="message",id="msg_%d"%time.time_ns(),role="assistant",status="in_progress",content=[])
                    ev("response.output_item.added",output_index=i,item=it)
                    for line in o[1].splitlines(True):
                        ev("response.output_text.delta",item_id=it["id"],output_index=i,content_index=0,delta=line); time.sleep(PACE)
                    it=dict(it,status="completed",content=[dict(type="output_text",text=o[1],annotations=[])])
                else: it=o; time.sleep(0.3); ev("response.output_item.added",output_index=i,item=it)
                ev("response.output_item.done",output_index=i,item=it); done.append(it)
            ev("response.completed",response=dict(id=rid,object="response",status="completed",output=done,usage=dict(input_tokens=10,input_tokens_details=None,output_tokens=10,output_tokens_details=None,total_tokens=20)))
        except (BrokenPipeError,ConnectionResetError): self.rec(p="broken")
        h.close_connection=True
    # ---- OpenAI chat completions
    def chat(self,h,body):
        msgs=body.get("messages",[]); user=""; calls=[]; res={}
        for m in msgs:
            c=m.get("content"); t=c if isinstance(c,str) else " ".join(x.get("text","") for x in (c or []) if isinstance(x,dict))
            if m["role"]=="user" and re.search(r"\bchart [a-z]|\bsay ",t): user=t; calls=[]; res={}
            for c in m.get("tool_calls") or []: calls.append(c)
            if m["role"]=="tool": res[m.get("tool_call_id")]=t
        tools=[t["function"]["name"] for t in body.get("tools",[]) if t.get("type")=="function"]
        names,n,twice,nofence=self.plan(user); fc=[c for c in calls if "tiles_chart" in c["function"]["name"] or (c["function"]["name"]=="execute" and "tiles" in c["function"].get("arguments","") and "chart" in c["function"].get("arguments",""))]
        tc=next((t for t in tools if t.endswith("tiles_chart")),None) or ("execute" if "execute" in tools else None)
        call=None; text=None
        def unwrap(v):
            # Code Mode returns the tool's result as JSON: find its block text
            try: j=json.loads(v)
            except Exception: return v
            out=[]
            def walk(x):
                if isinstance(x,str):
                    if "[tile:" in x: out.append(x)
                elif isinstance(x,dict): [walk(y) for y in x.values()]
                elif isinstance(x,list): [walk(y) for y in x]
            walk(j); return "\n".join(out) or v
        res={k:unwrap(v) for k,v in res.items()}
        if tc=="execute" and len(fc)<len(names): call=dict(index=0,id="call_%d"%time.time_ns(),type="function",function=dict(name="execute",arguments=json.dumps({"code":'return await tools["tiles"]["chart"](%s)'%json.dumps(self.intent(names[len(fc)]))})))
        elif tc and len(fc)<len(names): call=dict(index=0,id="call_%d"%time.time_ns(),type="function",function=dict(name=tc,arguments=json.dumps(self.intent(names[len(fc)]))))
        elif names and fc: text=self.reply([res.get(c["id"],"") for c in fc],n,twice,nofence)
        else: text="Title" if not tools else ("No chart tool here." if names else self.said(user))
        self.rec(p="chat",sys=[l for m in msgs if m["role"]=="system" for l in (m["content"] if isinstance(m["content"],str) else " ".join(x.get("text","") for x in m["content"])).splitlines() if "tiles" in l.lower() or "catalog" in l.lower()][:30],defs=[(t["function"]["name"],(t["function"].get("description") or "")[:1500],json.dumps(t["function"].get("parameters"))[:800]) for t in body.get("tools",[]) if t.get("type")=="function" and t["function"]["name"] in ("execute","skill","question")],tools=tools,user=user[:200],model=body.get("model"),out=[("function_call",tc)] if call else [("text",text[:120])],side=not tools,results=[v[:1800] for v in res.values()])
        base=dict(id="c%d"%time.time_ns(),object="chat.completion.chunk",created=int(time.time()),model=body.get("model"))
        if not body.get("stream"):
            return h.plain(200,dict(base,object="chat.completion",choices=[dict(index=0,message=dict(role="assistant",content=text,**({"tool_calls":[call]} if call else {})),finish_reason="tool_calls" if call else "stop")],usage=dict(prompt_tokens=10,completion_tokens=10,total_tokens=20)))
        h.send_response(200); h.send_header("content-type","text/event-stream"); h.send_header("connection","close"); h.end_headers()
        def ev(d,fin=None,**k): h.wfile.write(("data: "+json.dumps(dict(base,choices=[dict(index=0,delta=d,finish_reason=fin)],**k))+"\n\n").encode()); h.wfile.flush()
        try:
            ev({"role":"assistant","content":""})
            if call: time.sleep(0.2); ev({"tool_calls":[call]})
            else:
                for line in text.splitlines(True):
                    if "[tile:" in line and not os.path.exists(os.environ.get("MARK","/nonexistent")): open(os.environ["MARK"],"w").write(str(time.time()))
                    if "[tile:" in line: open(os.environ["MARK"]+".rows","a").write("%.3f %s\n"%(time.time(),line.split("]")[0]+"]"))
                    ev({"content":line}); time.sleep((float(os.environ.get("BLOCK_PACE","0.2")) if "[tile:" in line else PACE) if tools else 0)
            ev({},"tool_calls" if call else "stop",usage=dict(prompt_tokens=10,completion_tokens=10,total_tokens=20))
            h.wfile.write(b"data: [DONE]\n\n"); h.wfile.flush()
        except (BrokenPipeError,ConnectionResetError): self.rec(p="broken")
        h.close_connection=True
    # ---- Anthropic messages
    def messages(self,h,body):
        msgs=body.get("messages",[]); tools={t.get("name") for t in body.get("tools",[])}; user=""; uses=[]; res={}
        for m in msgs:
            bl=m["content"] if isinstance(m["content"],list) else [dict(type="text",text=m["content"])]
            for b in bl:
                if m["role"]=="user" and b.get("type")=="text" and re.search(r"\bchart [a-z]|\bsay ",b["text"]) and "system-reminder" not in b["text"]: user=b["text"]; uses=[]; res={}
                if b.get("type")=="tool_use": uses.append(b)
                if b.get("type")=="tool_result":
                    c=b.get("content",""); res[b["tool_use_id"]]=c if isinstance(c,str) else "\n".join(x.get("text","") for x in c)
        names,n,twice,nofence=self.plan(user); name="mcp__tiles__tiles_chart"
        fc=[u for u in uses if u["name"]==name]
        if not tools or not names or (names and not any("tiles_chart" in t for t in tools) and "ToolSearch" not in tools): out=[dict(type="text",text=self.said(user))]
        elif len(fc)<len(names):
            if name not in tools and "ToolSearch" in tools and not any(u["name"]=="ToolSearch" for u in uses):
                out=[dict(type="tool_use",name="ToolSearch",input={"query":"select:"+name,"max_results":5})]
            else: out=[dict(type="tool_use",name=name,input=self.intent(names[len(fc)]))]
        else: out=[dict(type="text",text=self.reply([res.get(u["id"],"") for u in fc],n,twice,nofence))]
        self.rec(p="messages",ntools=len(tools),user=user[:200],out=[(o["type"],o.get("name") or o.get("text")) for o in out],results=[v[:1800] for v in res.values()])
        for i,b in enumerate(out):
            if b["type"]=="tool_use": b["id"]="toolu_%d%d"%(time.time_ns(),i)
        stop="tool_use" if out[0]["type"]=="tool_use" else "end_turn"
        msg=dict(id="msg_%d"%time.time_ns(),type="message",role="assistant",model=body.get("model"),content=[],stop_reason=None,stop_sequence=None,usage=dict(input_tokens=10,output_tokens=1))
        if not body.get("stream"): msg.update(content=out,stop_reason=stop); return h.plain(200,msg)
        h.send_response(200); h.send_header("content-type","text/event-stream"); h.send_header("connection","close"); h.end_headers()
        def ev(t,**k):
            h.wfile.write(("event: %s\ndata: %s\n\n"%(t,json.dumps(dict(type=t,**k)))).encode()); h.wfile.flush()
        try:
            ev("message_start",message=msg)
            for i,b in enumerate(out):
                if b["type"]=="text":
                    ev("content_block_start",index=i,content_block=dict(type="text",text=""))
                    for line in b["text"].splitlines(True): ev("content_block_delta",index=i,delta=dict(type="text_delta",text=line)); time.sleep(PACE)
                else:
                    ev("content_block_start",index=i,content_block=dict(type="tool_use",id=b["id"],name=b["name"],input={}))
                    ev("content_block_delta",index=i,delta=dict(type="input_json_delta",partial_json=json.dumps(b["input"])))
                ev("content_block_stop",index=i)
            ev("message_delta",delta=dict(stop_reason=stop,stop_sequence=None),usage=dict(output_tokens=20)); ev("message_stop")
        except (BrokenPipeError,ConnectionResetError): self.rec(p="broken")
        h.close_connection=True
