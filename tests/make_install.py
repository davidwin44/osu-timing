#!/usr/bin/env python3
"""Builds a small fake osu!stable folder for the tests: osu!.db, a moved
Songs folder named by osu!.<user>.cfg, and an empty Data/r."""

import shutil
import struct
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent / "fixtures"


def text(value):
    data = value.encode()
    if not data:
        return b"\x00"
    length = bytearray()
    n = len(data)
    while True:
        byte = n & 127
        n >>= 7
        length.append(byte | (128 if n else 0))
        if not n:
            break
    return b"\x0b" + bytes(length) + data


def entry(version, md5, folder, file, local_offset):
    body = b""
    for value in ["Artist", "", "Title", "", "Mapper", "Diff", "audio.mp3"]:
        body += text(value)
    body += text(md5) + text(file)
    body += struct.pack("<BhhhQ", 4, 1, 1, 0, 0)
    body += bytes(4) if version < 20140609 else struct.pack("<ffff", 5, 4, 5, 5)
    body += struct.pack("<d", 1.4)
    if version >= 20140609:
        pair = b"\x08" + struct.pack("<i", 0) + (b"\x0c" + struct.pack("<f", 2.5) if version >= 20250107 else b"\x0d" + struct.pack("<d", 2.5))
        for _ in range(4):
            body += struct.pack("<i", 2) + pair * 2
    body += struct.pack("<iii", 60, 60000, 1000)
    body += struct.pack("<i", 1) + struct.pack("<dd?", 500.0, 0.0, True)
    body += struct.pack("<iii", 1, 2, 3) + bytes(4)
    body += struct.pack("<h", local_offset) + struct.pack("<f", 0.7) + b"\x00"
    body += text("") + text("tags") + struct.pack("<h", 0) + text("")
    body += struct.pack("<?Q?", False, 0, False) + text(folder)
    body += struct.pack("<Q", 0) + bytes(5)
    if version < 20140609:
        body += bytes(2)
    body += struct.pack("<iB", 0, 0)
    if version < 20191106:
        body = struct.pack("<i", len(body)) + body
    return body


def stamp(source, target):
    """Copies a replay with its play time set to now."""
    import time
    data = bytearray(Path(source).read_bytes())

    def skip_text(position):
        if data[position] == 0:
            return position + 1
        position += 1
        length = shift = 0
        while True:
            byte = data[position]
            position += 1
            length |= (byte & 127) << shift
            shift += 7
            if byte < 128:
                return position + length

    position = 5
    for _ in range(3):  # Beatmap hash, player, replay hash
        position = skip_text(position)
    position = skip_text(position + 19 + 4)  # Counts, score, combo, perfect, mods, life graph
    ticks = 621355968000000000 + int(time.time() * 10_000_000)
    data[position:position + 8] = struct.pack("<q", ticks)
    Path(target).write_bytes(data)


def main():
    if sys.argv[1] == "stamp":
        stamp(sys.argv[2], sys.argv[3])
        return
    root = Path(sys.argv[1])
    version = int(sys.argv[2]) if len(sys.argv) > 2 else 20250108
    shutil.rmtree(root, ignore_errors=True)
    songs = root / "Beatmaps"
    (root / "Data" / "r").mkdir(parents=True)
    for folder, name in [("1 Real", "real.osu"), ("2 Timing", "timing.osu")]:
        (songs / folder).mkdir(parents=True)
        shutil.copy(FIXTURES / name, songs / folder / name)
    (root / "osu!.Player.cfg").write_text("Volume = 80\nBeatmapDirectory = Beatmaps\n")

    import hashlib
    md5 = lambda name: hashlib.md5((FIXTURES / name).read_bytes()).hexdigest()
    entries = [
        entry(version, md5("real.osu"), "1 Real", "real.osu", 0),
        entry(version, md5("timing.osu"), "2 Timing", "timing.osu", 15),
    ]
    header = struct.pack("<ii?Q", version, 2, True, 0) + text("Player") + struct.pack("<i", len(entries))
    (root / "osu!.db").write_bytes(header + b"".join(entries) + struct.pack("<i", 0))


if __name__ == "__main__":
    main()
