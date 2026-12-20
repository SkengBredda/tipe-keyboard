"""Build Tipe's compact English -> Japanese word list from JMdict.

Input: the jamdict SQLite database (pip package `jamdict-data`, file jamdict.db).
Output: data/en-ja.tsv with lines
`english<TAB>kana<TAB>kanji<TAB>meaning<TAB>role<TAB>context words`,
best match first for each English key, at most MAX_PER_KEY lines per key.
role is how the English word is used in that sense: v verb, n noun, a adjective,
r adverb, x expression. context words are other words from the entry's meanings,
used to pick the right sense from the words around it.

Only common words (JMdict priority tags) are kept so the file stays small.
JMdict is (c) the Electronic Dictionary Research and Development Group, CC BY-SA 4.0.

Usage: python tools/build_dict.py path/to/jamdict.db data/en-ja.tsv
"""
import re
import sqlite3
import sys
from collections import defaultdict

MAX_PER_KEY = 6
MAX_CONTEXT = 18
MAX_SENSES = 3
MAX_KEY_WORDS = 3


def priority_rank(tags):
    """Lower is more common. None if the word has no priority tag."""
    tags = set(tags)
    if not tags & {"news1", "news2", "ichi1", "ichi2", "spec1", "spec2", "gai1", "gai2"} and not any(
        t.startswith("nf") for t in tags
    ):
        return None
    nf = [int(t[2:]) for t in tags if t.startswith("nf")]  # nf01..nf48, 500 words per band
    r = min(nf) if nf else 40
    # Each "very common" list the word appears in pulls it up.
    r -= 8 * len(tags & {"ichi1", "news1", "spec1"})
    r -= 3 * len(tags & {"spec2", "news2", "ichi2"})
    if "gai1" in tags or "gai2" in tags:
        r += 6  # loanwords: keep, but prefer native words for learning
    return r


STOP = set("""a an the to of in on at by for with from as or and but not no be is are was were
been being it its this that these those one some any etc esp e g i e oneself someone something
very more most such than so also into out up down over about which who what when where how
""".split())
WORD = re.compile(r"[a-z]{3,}")


def role_of(gloss, pos):
    if gloss.lower().startswith("to "):
        return "v"
    if any("adjective" in p or "adjectival" in p or "keiyodoshi" in p or "prenominal" in p for p in pos):
        return "a"
    if any(p.startswith("adverb") for p in pos):
        return "r"
    if any(p.startswith(("expressions", "interjection")) for p in pos):
        return "x"
    return "n"


PAREN = re.compile(r"\([^()]*\)")
LEAD = re.compile(r"^(to be |to |a |an |the )")


def keys_for(gloss):
    g = gloss
    while PAREN.search(g):
        g = PAREN.sub("", g)
    g = re.sub(r"\s+", " ", g).strip().lower()
    g = g.replace("\u2019", "'")
    out = []
    for part in g.split(";"):
        part = part.strip().strip(".!?,")
        exact = part
        part = LEAD.sub("", part).strip()
        if not part or not re.fullmatch(r"[a-z][a-z' -]*", part):
            continue
        if len(part.split()) > MAX_KEY_WORDS:
            continue
        out.append((part, exact == part or exact == "to " + part))
    return out


def main(db_path, out_path):
    c = sqlite3.connect(db_path)
    kana_by_entry = defaultdict(list)  # idseq -> [(rank, id, text)]
    for kid, idseq, text in c.execute("select ID, idseq, text from Kana order by ID"):
        kana_by_entry[idseq].append([None, kid, text])
    kanji_by_entry = defaultdict(list)
    for kid, idseq, text in c.execute("select ID, idseq, text from Kanji order by ID"):
        kanji_by_entry[idseq].append([None, kid, text])
    knp = defaultdict(list)
    for kid, t in c.execute("select kid, text from KNP"):
        knp[kid].append(t)
    kjp = defaultdict(list)
    for kid, t in c.execute("select kid, text from KJP"):
        kjp[kid].append(t)
    irregular_kanji = {kid for (kid,) in c.execute("select kid from KJI")}

    usually_kana = set()
    sense_rows = defaultdict(list)  # idseq -> [sid]
    for sid, idseq in c.execute("select ID, idseq from Sense order by ID"):
        sense_rows[idseq].append(sid)
    pos_of = defaultdict(list)
    for sid, t in c.execute("select sid, text from pos"):
        pos_of[sid].append(t)
    for sid, t in c.execute("select sid, text from misc"):
        if t == "word usually written using kana alone":
            usually_kana.add(sid)
    glosses = defaultdict(list)
    for sid, text in c.execute("select sid, text from SenseGloss where lang='eng' order by rowid"):
        glosses[sid].append(text)

    candidates = defaultdict(dict)  # key -> {(kana, kanji): score}
    meaning = {}
    info = {}  # (key, pair) -> (role, context)
    for idseq, kanas in kana_by_entry.items():
        for k in kanas:
            k[0] = priority_rank(knp.get(k[1], []))
        kanjis = kanji_by_entry.get(idseq, [])
        for k in kanjis:
            k[0] = priority_rank(kjp.get(k[1], []))
        ranks = [k[0] for k in kanas + kanjis if k[0] is not None]
        if not ranks:
            continue
        rank = min(ranks)
        kana = min(kanas, key=lambda k: (k[0] is None, k[0] or 0, k[1]))[2]
        good_kanji = [k for k in kanjis if k[1] not in irregular_kanji]
        all_senses = sense_rows.get(idseq, [])
        # Basic everyday words tend to have many senses; use that as a tiebreaker.
        rank -= min(len(all_senses), 10)
        senses = all_senses[:MAX_SENSES]
        context = []
        for sid in all_senses[:8]:
            for gl in glosses.get(sid, []):
                for w in WORD.findall(gl.lower()):
                    if w not in STOP and w not in context:
                        context.append(w)
        context = context[: MAX_CONTEXT + 4]
        current_pos = []
        kanji = ""
        if good_kanji and not (senses and senses[0] in usually_kana):
            kanji = min(good_kanji, key=lambda k: (k[0] is None, k[0] or 0, k[1]))[2]
        for si, sid in enumerate(senses):
            # In JMdict a sense without its own part of speech inherits the previous one.
            if pos_of.get(sid):
                current_pos = pos_of[sid]
            for gi, gl in enumerate(glosses.get(sid, [])[:4]):
                for key, exact in keys_for(gl):
                    score = rank + si * 16 + gi * 6 + (0 if exact else 6)
                    pair = (kana, kanji)
                    old = candidates[key].get(pair)
                    if old is None or score < old:
                        candidates[key][pair] = score
                        meaning[(key, pair)] = glosses[sid][0]
                        ctx = [w for w in context if w != key][:MAX_CONTEXT]
                        info[(key, pair)] = (role_of(gl, current_pos), " ".join(ctx))

    overrides = defaultdict(list)
    import os
    ov_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "overrides.tsv")
    with open(ov_path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            parts = line.rstrip("\n").split("\t")
            key, kana, kanji, m = parts[:4]
            role = parts[4] if len(parts) > 4 else ("v" if m.startswith("to ") else "n")
            overrides[key].append((kana, kanji, m, role))

    lines = 0
    with open(out_path, "w", encoding="utf-8", newline="\n") as f:
        for key in sorted(set(candidates) | set(overrides)):
            written = set()
            for kana, kanji, m, role in overrides.get(key, []):
                ctx = ""
                for (k2, pair), (r2, c2) in ((k, v) for k, v in info.items() if k[0] == key):
                    if pair[0] == kana:
                        ctx = c2
                f.write(f"{key}\t{kana}\t{kanji}\t{m}\t{role}\t{ctx}\n")
                written.add(kana)
                lines += 1
            best = sorted(candidates.get(key, {}).items(), key=lambda kv: kv[1])
            best = [b for b in best if b[0][0] not in written][: MAX_PER_KEY - len(written)]
            for (kana, kanji), _ in best:
                m = meaning[(key, (kana, kanji))].replace("\t", " ")
                role, ctx = info[(key, (kana, kanji))]
                f.write(f"{key}\t{kana}\t{kanji}\t{m}\t{role}\t{ctx}\n")
                lines += 1
    print(f"{len(candidates)} English keys, {lines} lines -> {out_path}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
