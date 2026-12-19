"""Contoh API Dynamic Island (Python 3.8+, tanpa pustaka tambahan): aktivitas unduhan dengan
progress & tombol Batal. Jalankan saat island berjalan:  python examples/api/unduh.py
"""
import json
import os
import time

PIPE = r"\\.\pipe\dynamic-island-" + os.environ.get("USERNAME", "user")


class Island:
    def __init__(self):
        self.pipe = open(PIPE, "r+b", buffering=0)
        self.buffer = b""
        self.next_req = 1
        self.events = []

    def _readline(self):
        while b"\n" not in self.buffer:
            chunk = self.pipe.read(65536)
            if not chunk:
                raise ConnectionError("island menutup koneksi")
            self.buffer += chunk
        line, self.buffer = self.buffer.split(b"\n", 1)
        return json.loads(line)

    def send(self, op, **fields):
        req = self.next_req
        self.next_req += 1
        message = {"v": 1, "req": req, "op": op, **fields}
        self.pipe.write((json.dumps(message) + "\n").encode("utf-8"))
        while True:
            reply = self._readline()
            if "event" in reply:
                self.events.append(reply)
                continue
            if reply.get("req") != req:
                continue
            if not reply["ok"]:
                raise RuntimeError(f"{reply['error']['code']}: {reply['error']['message']}")
            return reply.get("result")

    def cancelled(self, activity_id, button):
        return any(e.get("event") == "action" and e.get("id") == activity_id and e.get("button") == button
                   for e in self.events)


def main():
    island = Island()
    island.send("subscribe")
    island.send(
        "activity.start",
        id="unduh-python",
        tint="#0A84FF",
        priority="high",
        compact={"leading": {"icon": "download"}, "trailing": {"progress": 0}},
        expanded={
            "leading": {"icon": "download"},
            "center": {"text": "Mengunduh", "subtitle": "contoh-python.zip"},
            "bottom": {"progress": 0, "text": "0 MB / 40 MB", "buttons": [{"id": "batal", "label": "Batal"}]},
        },
    )
    cancelled = False
    for i in range(1, 21):
        time.sleep(0.4)
        if island.cancelled("unduh-python", "batal"):
            cancelled = True
            break
        p = i / 20
        island.send(
            "activity.update",
            id="unduh-python",
            compact={"trailing": {"progress": p}},
            expanded={"bottom": {"progress": p, "text": f"{i * 2} MB / 40 MB"}},
        )
    island.send("activity.end", id="unduh-python", dismiss_after=0 if cancelled else 1)
    if cancelled:
        island.send("alert.show", title="Unduhan dibatalkan", icon="close", tint="#FF453A")
    else:
        island.send("alert.show", title="Unduhan selesai", text="contoh-python.zip (40 MB)", icon="check",
                    tint="#34C759")


if __name__ == "__main__":
    main()
