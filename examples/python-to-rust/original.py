#!/usr/bin/env python3
"""The original: print the 3 most frequent words of stdin, one `count word` per line.
Words are runs of ASCII letters, compared case-insensitively. Ties break alphabetically."""
import re
import sys
from collections import Counter

words = re.findall(r"[a-z]+", sys.stdin.read().lower())
for word, n in sorted(Counter(words).items(), key=lambda kv: (-kv[1], kv[0]))[:3]:
    print(f"{n} {word}")
