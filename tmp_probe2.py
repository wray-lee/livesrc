
import json, urllib.request, urllib.parse, sys
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
CID="kimne78kx3ncx6brgo4mv6wki5h1ko"
UA="Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
def gql(payload):
    req=urllib.request.Request("https://gql.twitch.tv/gql", data=json.dumps(payload).encode(), headers={"Client-ID":CID,"Content-Type":"text/plain;charset=UTF-8","User-Agent":UA}, method="POST")
    with urllib.request.urlopen(req, timeout=20) as r: return json.loads(r.read().decode())
def token(login):
    payload=[{"query": 'query PlaybackAccessToken($login: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: "web", playerBackend: "mediaplayer", playerType: "site"}) { value signature } }', "variables":{"login":login}}]
    resp=gql(payload)
    d=resp[0].get("data") or {}
    t=d.get("streamPlaybackAccessToken")
    return t
def usher(login, sig, tok, ver):
    import random
    p=random.randint(1000000,9999999)
    if ver==2:
        url=f"https://usher.ttvnw.net/api/v2/channel/hls/{login}.m3u8?platform=web&p={p}&allow_source=true&allow_audio_only=true&playlist_include_framerate=true&multigroup_video=true&supported_codecs=h264,h265,av1&sig={sig}&token={urllib.parse.quote(tok,safe='')}&fast_bread=true"
    else:
        url=f"https://usher.ttvnw.net/api/channel/hls/{login}.m3u8?allow_source=true&allow_audio_only=true&allow_spectre=true&p={p}&platform=web&player=twitchweb&supported_codecs=av1,h265,h264&playlist_include_framerate=true&sig={sig}&token={urllib.parse.quote(tok,safe='')}"
    req=urllib.request.Request(url, headers={"User-Agent":UA,"Referer":"https://player.twitch.tv","Origin":"https://player.twitch.tv"})
    try:
        with urllib.request.urlopen(req, timeout=20) as r: return r.status, r.read().decode()[:4000]
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()[:1000]
for login in ["dakotaz","shroud"]:
    t=token(login)
    print("TOKEN", login, sorted(t.keys()) if t else t)
    if t:
        inner=json.loads(t["value"])
        print(" INNER_KEYS", sorted(inner.keys()))
        print(" AUTH", inner.get("authorization"))
        print(" CHANSUB", inner.get("chansub"))
        print(" GEOBLOCK", inner.get("geoblock_reason"))
        for ver in [2,1]:
            st,body=usher(login,t["signature"],t["value"],ver)
            print(f" USHER v{ver} {login} status={st}")
            lines=[l for l in body.splitlines() if "STREAM-INF" in l or "MEDIA" in l or l.startswith("https") or "SESSION-DATA" in l or "TWITCH-INFO" in l or "error" in l.lower()]
            for l in lines[:25]: print("  ", l[:400])
            print("  TOTAL_BYTES", len(body))
