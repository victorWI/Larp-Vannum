#!/usr/bin/env python3
"""Writes package/shader-names.tsv: program hash, readable name.

The names are those the source's own comments and tables give. The program
reads the file in a measuring run (LARP_SHADER_NAMES), so its report says what
each shader is. Usage: shader_names.py <source tree> [<another tree> ...]
"""
import pathlib
import re
import sys

IDENT = r"((?:CS_|PS_|VS_|MS_)?[A-Z][A-Za-z0-9]*[a-z][A-Za-z0-9_]*)"
NOT_NAMES = {"TOPO", "TEXCOORD", "Written", "The", "This", "Its", "Adapted"}


def collect(root, names):
    def put(key, name):
        name = re.sub(r"_[0-9a-f]{8}(_Wrapped)?$", "", name.strip(" ._"))
        name = re.sub(r"_Wrapped$", "", name)
        if len(name) >= 5 and name not in NOT_NAMES and len(name) > len(names.get(key, "")):
            names[key] = name

    for path in sorted(root.glob("shaders/**/*.hlsl")):
        key = path.name[:16]
        if not re.fullmatch(r"[0-9a-f]{16}", key):
            continue
        head = path.read_text(encoding="utf-8", errors="replace")[:1500]
        for pattern in (key + r",? (?:compute|pixel|vertex|mesh): " + IDENT, key + r" \(" + IDENT):
            if found := re.search(pattern, head):
                put(key, found.group(1))
    for path in sorted(root.glob("crates/**/*.rs")):
        text = path.read_text(encoding="utf-8", errors="replace")
        for found in re.finditer(r'"([0-9a-f]{16})"[^\n"]{0,30}(?://\s*|")' + IDENT, text):
            put(found.group(1), found.group(2))
        for found in re.finditer(r"\b([0-9a-f]{16})\b`?\s*\(`?" + IDENT + r"`?[),]", text):
            put(found.group(1), found.group(2))
        for found in re.finditer(r"`" + IDENT + r"`\s*\(`?([0-9a-f]{16})`?[),]", text):
            put(found.group(2), found.group(1))


def main():
    names = {}
    for tree in sys.argv[1:] or ["."]:
        collect(pathlib.Path(tree), names)
    out = pathlib.Path(__file__).parent.parent / "package" / "shader-names.tsv"
    out.write_text("".join(f"{k}\t{v}\n" for k, v in sorted(names.items())), encoding="utf-8", newline="\n")
    print(f"{len(names)} names in {out}")


if __name__ == "__main__":
    main()
