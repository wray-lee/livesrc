
import json, subprocess, sys, os, re, urllib.parse
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
CID="kimne78kx3ncx6brgo4mv6wki5h1ko"
UA="Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
BASE="F:/Projects/live"
def curl(args, out):
    cmd=["curl","-sS","-o",out]+args
    r=subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode!=0: raise RuntimeError(f"curl failed {r.returncode} {r.stderr[:300]}")
def gql_body(login):
    return [
      {"operationName":"StreamMetadata","variables":{"channelLogin":login,"includeIsDJ":True},"extensions":{"persistedQuery":{"version":1,"sha256Hash":"ad022ca32220d5523d03a23cbcb5beaa1e0999889c1f8f78f9f2520dafb5cae6"}}},
      {"operationName":"ComscoreStreamingQuery","variables":{"channel":login,"clipSlug":"","isClip":False,"isLive":True,"isVodOrCollection":False,"vodID":""},"extensions":{"persistedQuery":{"version":1,"sha256Hash":"e1edae8122517d013405f237ffcc124515dc6ded82480a88daef69c83b53ac01"}}},
    ]
def record_meta(login, tag):
    bodyf=f"{BASE}/tmp_meta_{tag}.json"; outf=f"{BASE}/tmp_meta_{tag}_resp.json"
    open(bodyf,"w",encoding="utf-8").write(json.dumps(gql_body(login)))
    curl(["-X","POST","https://gql.twitch.tv/gql","-H",f"Client-ID: {CID}","-H","Content-Type: text/plain;charset=UTF-8","-H",f"User-Agent: {UA}","--data-binary",f"@{bodyf}"], outf)
    resp=json.load(open(outf,encoding="utf-8"))
    return resp
def token_body(login):
    q='query PlaybackAccessToken($login: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: "web", playerBackend: "mediaplayer", playerType: "site"}) { value signature } }'
    return [{"query":q,"variables":{"login":login}}]
def record_token(login):
    bodyf=f"{BASE}/tmp_tok.json"; outf=f"{BASE}/tmp_tok_resp.json"
    open(bodyf,"w",encoding="utf-8").write(json.dumps(token_body(login)))
    curl(["-X","POST","https://gql.twitch.tv/gql","-H",f"Client-ID: {CID}","-H","Content-Type: text/plain;charset=UTF-8","-H",f"User-Agent: {UA}","--data-binary",f"@{bodyf}"], outf)
    return json.load(open(outf,encoding="utf-8"))
def show(tag, resp):
    print("===",tag, type(resp).__name__, len(resp) if isinstance(resp,list) else "")
    if isinstance(resp,list):
        for i,it in enumerate(resp):
            d=it.get("data") if isinstance(it,dict) else None
            print(f" [{i}] data keys:", sorted(d.keys()) if isinstance(d,dict) else d)
            if isinstance(d,dict):
                for k,v in d.items():
                    if isinstance(v,dict): print(f"   {k}: {sorted(v.keys())}")
                    elif v is None: print(f"   {k}: null")
                    else: print(f"   {k}: {type(v).__name__}")
def redact_playlist(body):
    out=[]
    for line in body.splitlines():
        if line.startswith("#EXT-X-SESSION-DATA"): continue
        if line.startswith("#EXT-X-TWITCH-INFO"): continue
        out.append(line)
    return "\n".join(out)+"\n"
def redact_token_resp(resp):
    t=resp[0]["data"]["streamPlaybackAccessToken"]
    inner=json.loads(t["value"]); inner["user_ip"]="0.0.0.0"
    t["value"]=json.dumps(inner, separators=(",",":"))
    return resp
os.makedirs(f"{BASE}/crates/livesrc-core/tests/fixtures/twitch", exist_ok=True)
scenarios={}
# live dakotaz
meta=record_meta("dakotaz","live"); show("live meta", meta)
tok=record_token("dakotaz"); show("live token", tok)
t=tok[0]["data"]["streamPlaybackAccessToken"]
usher=f"https://usher.ttvnw.net/api/v2/channel/hls/dakotaz.m3u8?platform=web&p=1234567&allow_source=true&allow_audio_only=true&playlist_include_framerate=true&multigroup_video=true&supported_codecs=h264,h265,av1&sig={t['signature']}&token={urllib.parse.quote(t['value'],safe='')}&fast_bread=true"
outf=f"{BASE}/tmp_usher.m3u8"
curl(["-H",f"User-Agent: {UA}","-H","Referer: https://player.twitch.tv","-H","Origin: https://player.twitch.tv", usher], outf)
playlist=open(outf,encoding="utf-8").read()
print("usher bytes", len(playlist), "variants", playlist.count("#EXT-X-STREAM-INF"))
print("first variant URL len", [len(l) for l in playlist.splitlines() if l.startswith("https")][:2])
scenarios["live"]=[
 {"method":"POST","url_prefix":"https://gql.twitch.tv/gql","body_contains":"StreamMetadata","status":200,"headers":[],"body":json.dumps(meta)},
 {"method":"POST","url_prefix":"https://gql.twitch.tv/gql","body_contains":"streamPlaybackAccessToken","status":200,"headers":[],"body":json.dumps(redact_token_resp(tok))},
 {"method":"GET","url_prefix":"https://usher.ttvnw.net/api/v2/channel/hls/dakotaz.m3u8","body_contains":None,"status":200,"headers":[],"body":redact_playlist(playlist)},
]
# offline shroud
meta2=record_meta("shroud","offline"); show("offline meta", meta2)
scenarios["offline"]=[
 {"method":"POST","url_prefix":"https://gql.twitch.tv/gql","body_contains":"StreamMetadata","status":200,"headers":[],"body":json.dumps(meta2)},
]
# nonexistent
meta3=record_meta("thischanneltotallydoesnotexist12345","nope"); show("nope meta", meta3)
scenarios["nonexistent"]=[
 {"method":"POST","url_prefix":"https://gql.twitch.tv/gql","body_contains":"StreamMetadata","status":200,"headers":[],"body":json.dumps(meta3)},
]
for name,entries in scenarios.items():
    p=f"{BASE}/crates/livesrc-core/tests/fixtures/twitch/{name}.json"
    json.dump(entries, open(p,"w",encoding="utf-8"), ensure_ascii=False, indent=1)
    print("wrote", p, os.path.getsize(p))
# keep first variant url for ffprobe check
first=[l for l in playlist.splitlines() if l.startswith("https")][0]
open(f"{BASE}/tmp_first_variant.txt","w").write(first)
print("first variant saved")
