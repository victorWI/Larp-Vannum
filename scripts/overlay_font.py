#!/usr/bin/env python3
"""Makes crates/larp-gpu/src/overlay/sans.bin: Archivo (OFL) as smooth glyphs for the in-game panels.

Usage: overlay_font.py      (needs fonttools, brotli and pillow)

Format, little endian: "VSF1", u16 glyphs a weight, u16 pixels an em; then for both weights
(text, strong) for each glyph u32 character, u16 advance in 1/16 pixel, i16 left, i16 top
(above the baseline), u16 width, u16 height, u32 place in the data; then the data, the
coverage in four bits a pixel, rows padded to whole bytes.
"""
import io
import pathlib
import struct

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
EM = 64
CHARS = [chr(c) for c in range(0x20, 0x7F)] + list("·…‹›•–")

heads, data = [], bytearray()
for weight, width in ((540, 100), (720, 102)):
    font = TTFont(ROOT / "launcher/src/fonts/archivo-latin.woff2")
    instantiateVariableFont(font, {"wght": weight, "wdth": width}, inplace=True)
    # Figures of one width, so that a number that counts does not jitter.
    swap = {}
    gsub = font["GSUB"].table
    for record in gsub.FeatureList.FeatureRecord:
        if record.FeatureTag == "tnum":
            for index in record.Feature.LookupListIndex:
                for table in gsub.LookupList.Lookup[index].SubTable:
                    swap.update(getattr(getattr(table, "ExtSubTable", table), "mapping", {}))
    for cmap in font["cmap"].tables:
        for code in range(0x30, 0x3A):
            if code in cmap.cmap:
                cmap.cmap[code] = swap.get(cmap.cmap[code], cmap.cmap[code])
    font.flavor = None
    file = io.BytesIO()
    font.save(file)
    face = ImageFont.truetype(io.BytesIO(file.getvalue()), EM, layout_engine=ImageFont.Layout.BASIC)
    for char in CHARS:
        box = face.getbbox(char, anchor="ls")
        w, h = max(0, box[2] - box[0]), max(0, box[3] - box[1])
        image = Image.new("L", (max(w, 1), max(h, 1)))
        ImageDraw.Draw(image).text((-box[0], -box[1]), char, fill=255, font=face, anchor="ls")
        if char == " ":
            w = h = 0
        heads.append(struct.pack("<IHhhHHI", ord(char), round(face.getlength(char) * 16), box[0], -box[1], w, h, len(data)))
        for y in range(h):
            row = [(image.getpixel((x, y)) * 15 + 127) // 255 for x in range(w)] + [0]
            data += bytes(row[x] | row[x + 1] << 4 for x in range(0, w, 2))

out = b"VSF1" + struct.pack("<HH", len(CHARS), EM) + b"".join(heads) + bytes(data)
(ROOT / "crates/larp-gpu/src/overlay/sans.bin").write_bytes(out)
print(len(out), "bytes")
