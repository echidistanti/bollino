"""Answers like MusicBrainz and the Cover Art Archive, for the pictures: the real ones are often busy for shared machines."""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TRACKS = [("La primavera: I. Allegro", 212), ("La primavera: II. Largo", 157), ("La primavera: III. Allegro", 246),
          ("L'estate: I. Allegro non molto", 330), ("L'estate: II. Adagio", 134), ("L'estate: III. Presto", 170),
          ("L'autunno: I. Allegro", 300)]
WHO = [{"name": "Antonio Vivaldi", "joinphrase": "; "}, {"name": "I Musici"}]


def release(i, date, country, label, tracks):
    return {"id": f"r{i}", "title": "Le quattro stagioni", "date": date, "country": country, "track-count": tracks,
            "artist-credit": WHO, "label-info": [{"label": {"name": label}}], "media": [{"format": "CD"}]}


ALBUM = {"id": "r2", "title": "Le quattro stagioni", "date": "1970-03", "artist-credit": WHO, "genres": [],
         "release-group": {"genres": [{"name": "baroque", "count": 4}]},
         "media": [{"position": 1, "track-count": len(TRACKS), "tracks": [
             {"position": n, "title": t, "length": s * 1000, "artist-credit": WHO} for n, (t, s) in enumerate(TRACKS, 1)]}]}
FOUND = {"releases": [release(1, "1959", "NL", "Label A", 12), release(2, "1970-03", "IT", "Label B", 6),
                      release(3, "1995", "DE", "Label C", 12)]}


class Answer(BaseHTTPRequestHandler):
    def do_GET(self):
        if "/front" in self.path:
            with open(sys.argv[2], "rb") as f:
                body = f.read()
        else:
            body = json.dumps(FOUND if "query=" in self.path else ALBUM).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Answer).serve_forever()
