
import json, urllib.request, sys
CID="kimne78kx3ncx6brgo4mv6wki5h1ko"
UA="Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
def gql(payload, cid=CID):
    req=urllib.request.Request("https://gql.twitch.tv/gql", data=json.dumps(payload).encode(), headers={"Client-ID":cid,"Content-Type":"text/plain;charset=UTF-8","User-Agent":UA}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=20) as r: return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read().decode() or "{}")
def find(o,k):
    if isinstance(o,dict):
        if k in o: return o[k]
        for v in o.values():
            x=find(v,k)
            if x is not None: return x
    if isinstance(o,list):
        for v in o:
            x=find(v,k)
            if x is not None: return x
    return None
def meta(login):
    payload=[
      {"operationName":"StreamMetadata","variables":{"channelLogin":login,"includeIsDJ":True},"extensions":{"persistedQuery":{"version":1,"sha256Hash":"ad022ca32220d5523d03a23cbcb5beaa1e0999889c1f8f78f9f2520dafb5cae6"}}},
      {"operationName":"ComscoreStreamingQuery","variables":{"channel":login,"clipSlug":"","isClip":False,"isLive":True,"isVodOrCollection":False,"vodID":""},"extensions":{"persistedQuery":{"version":1,"sha256Hash":"e1edae8122517d013405f237ffcc124515dc6ded82480a88daef69c83b53ac01"}}},
    ]
    st,resp=gql(payload)
    out={"login":login,"http":st}
    if not isinstance(resp,list): out["resp_type"]=type(resp).__name__; out["resp"]=str(resp)[:300]; return out
    out["n"]=len(resp)
    for i,item in enumerate(resp):
        out[f"[{i}]keys"]=list(item.keys()) if isinstance(item,dict) else str(type(item))
        if isinstance(item,dict) and item.get("errors"): out[f"[{i}]errors"]=str(item["errors"])[:300]
    d0=(resp[0].get("data") or {}) if resp and isinstance(resp[0],dict) else {}
    user=d0.get("user")
    out["user_null"]=user is None
    if isinstance(user,dict):
        out["user_keys"]=sorted(user.keys())
        stm=user.get("stream")
        out["stream_null"]=stm is None
        if isinstance(stm,dict): out["stream_keys"]=sorted(stm.keys()); out["stream_type"]=stm.get("type"); out["viewers"]=(stm.get("viewersCount") or stm.get("viewers")); out["stream_id"]=stm.get("id")
        lb=user.get("lastBroadcast")
        if isinstance(lb,dict): out["lastBroadcast_title"]=lb.get("title")
    out["displayName"]=find(resp,"displayName")
    bs=find(resp,"broadcastSettings")
    if isinstance(bs,dict): out["broadcastSettings_title"]=bs.get("title"); out["bs_keys"]=sorted(bs.keys())
    gm=find(resp,"game")
    if isinstance(gm,dict): out["game_name"]=gm.get("name")
    return out
cands=["shroud","cloakzy","dakotaz","riotgames","monstercat","xqc","pokimane","thischanneltotallydoesnotexist12345"]
for c in cands:
    try: print(json.dumps(meta(c),ensure_ascii=False))
    except Exception as e: print(json.dumps({"login":c,"err":repr(e)[:200]}))
