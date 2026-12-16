
import json, urllib.request, urllib.parse, sys, random, re
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
CID="kimne78kx3ncx6brgo4mv6wki5h1ko"
UA="Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
def gql(payload):
    req=urllib.request.Request("https://gql.twitch.tv/gql", data=json.dumps(payload).encode(), headers={"Client-ID":CID,"Content-Type":"text/plain;charset=UTF-8","User-Agent":UA}, method="POST")
    with urllib.request.urlopen(req, timeout=20) as r: return json.loads(r.read().decode())
def token(login):
    payload=[{"query": 'query PlaybackAccessToken($login: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: "web", playerBackend: "mediaplayer", playerType: "site"}) { value signature } }', "variables":{"login":login}}]
    return gql(payload)[0]["data"]["streamPlaybackAccessToken"]
def usher_full(login, sig, tok):
    p=random.randint(1000000,9999999)
    url=f"https://usher.ttvnw.net/api/v2/channel/hls/{login}.m3u8?platform=web&p={p}&allow_source=true&allow_audio_only=true&playlist_include_framerate=true&multigroup_video=true&supported_codecs=h264,h265,av1&sig={sig}&token={urllib.parse.quote(tok,safe='')}&fast_bread=true"
    req=urllib.request.Request(url, headers={"User-Agent":UA,"Referer":"https://player.twitch.tv","Origin":"https://player.twitch.tv"})
    with urllib.request.urlopen(req, timeout=20) as r: return r.read().decode()
t=token("dakotaz")
body=usher_full("dakotaz", t["signature"], t["value"])
print("BYTES", len(body))
for line in body.splitlines():
    if line.startswith("#EXT-X-STREAM-INF") or line.startswith("#EXT-X-MEDIA"):
        print(line[:600])
    elif line.startswith("https://"):
        print("URI", line[:160]+"...len="+str(len(line)))
# also v1 full names
p=random.randint(1000000,9999999)
url=f"https://usher.ttvnw.net/api/channel/hls/dakotaz.m3u8?allow_source=true&allow_audio_only=true&allow_spectre=true&p={p}&platform=web&player=twitchweb&supported_codecs=av1,h265,h264&playlist_include_framerate=true&sig={t['signature']}&token={urllib.parse.quote(t['value'],safe='')}"
req=urllib.request.Request(url, headers={"User-Agent":UA,"Referer":"https://player.twitch.tv","Origin":"https://player.twitch.tv"})
v1=urllib.request.urlopen(req,timeout=20).read().decode()
print("===V1===")
for line in v1.splitlines():
    if line.startswith("#EXT-X-STREAM-INF") or line.startswith("#EXT-X-MEDIA"):
        print(line[:600])
