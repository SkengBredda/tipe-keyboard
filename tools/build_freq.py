"""Build data/en-freq.tsv: common English words with a frequency score, for suggestions.

Input: wordfreq's large_en.msgpack.gz (pip package `wordfreq`, data under CC BY-SA 4.0).
Output lines: `word<TAB>zipf*100`, most frequent first. Zipf 7 = "the", 3 = rare.

Usage: python tools/build_freq.py path/to/large_en.msgpack.gz data/en-freq.tsv
"""
import gzip
import re
import sys

import msgpack

MAX_WORDS = 30000


def main(src, out):
    buckets = msgpack.unpackb(gzip.open(src).read(), raw=False)[1:]
    words = []
    for i, bucket in enumerate(buckets):
        zipf = 900 - i  # bucket i holds words at 10^(-i/100) frequency
        for w in bucket:
            if re.fullmatch(r"[a-z][a-z']*", w) and (len(w) > 1 or w in ("a", "i")):
                words.append((w, zipf))
        if len(words) >= MAX_WORDS:
            break
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        for w, z in words[:MAX_WORDS]:
            f.write(f"{w}\t{z}\n")
    print(f"{min(len(words), MAX_WORDS)} words -> {out}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
