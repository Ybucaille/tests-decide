#!/bin/sh
# Image comparison demo: ImageMagick's `-flop` (original) vs a Pillow rewrite.
# Same pixels, different PNG encoders: byte-exact comparison fails, pixel comparison passes.
# A planted bug (the last column is dropped before mirroring) is then caught at an exact pixel.
# Needs: tests-decide, ImageMagick (`convert`), Python 3 with Pillow.
set -eu
TD=${TD:-tests-decide}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; cd "$work"; mkdir corpus
python3 - <<'PY'
import random
from PIL import Image
rnd = random.Random(1)
for i in range(100):
    w, h = rnd.randint(1, 40), rnd.randint(1, 40)
    im = Image.new("RGBA", (w, h))
    im.putdata([tuple(rnd.randrange(256) for _ in range(4)) for _ in range(w * h)])
    im.save(f"corpus/{i:03}.png")
PY
cat > flop.py <<'PY'
import sys
from PIL import Image, ImageOps
im = Image.open(sys.argv[1]).convert("RGBA")
if len(sys.argv) > 3 and sys.argv[3] == "bug" and im.width > 1:
    m = ImageOps.mirror(im.crop((0, 0, im.width - 1, im.height)))   # planted bug
    im.paste(m, (0, 0))
else:
    im = ImageOps.mirror(im)
im.save(sys.argv[2])
PY
run() { # mode rewrite-extra
cat > tests-decide.toml <<TOML
[original]
run = "convert {input} -flop PNG32:{output}"
output_name = "out.png"
[rewrite]
run = "python3 flop.py {input} {output} $2"
output_name = "out.png"
[cases]
inputs = "corpus/*.png"
[compare]
output = "$1"
stdout = "ignore"
stderr = "ignore"   # ImageMagick 7 prints a deprecation notice for convert
TOML
$TD record >/dev/null; printf '%-26s' "output=$1 $2:"; $TD check --show 1 | grep -E 'identical|differing|output file' | tr -s ' ' | tr '\n' ' '; echo; }
run exact ""      || true
run image ""      || true
run image bug     || true
