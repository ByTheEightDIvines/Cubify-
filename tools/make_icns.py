#!/usr/bin/env python3

import io
import struct

from PIL import Image

SRC = "crates/cubify-app/assets/icon/cubify_512.png"
OUT = "crates/cubify-app/assets/icon/cubify.icns"

logo = Image.open(SRC).convert("RGBA")
big = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
big.alpha_composite(logo.resize((824, 824), Image.LANCZOS), (100, 100))

chunks = []
for kind, size in [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256),
                   (b"ic09", 512), (b"ic10", 1024), (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512)]:
    img = big if size == 1024 else big.resize((size, size), Image.LANCZOS)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    data = buf.getvalue()
    chunks.append(kind + struct.pack(">I", len(data) + 8) + data)

body = b"".join(chunks)
with open(OUT, "wb") as f:
    f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)
print(OUT, len(body) + 8, "bytes")
