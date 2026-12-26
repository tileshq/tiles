#!/usr/bin/env python3
"""Pass/fail check of one pull request title and description, or of one commit message,
comment, added file name or added document.

    python3 check_pr.py --title "fix(cli): ..." --body body.md [--visual] [--deny words.txt]
    python3 check_pr.py --text message.txt [--deny words.txt]
    python3 check_pr.py --name docs/adr/ADR-1-a-record.md [--deny words.txt]
    python3 check_pr.py --doc record.md [--deny words.txt]
    python3 check_pr.py --kind docs/adr/ADR-1-a-record.md
    python3 check_pr.py --tree --deny words.txt

--visual   the change is visible in a terminal, so a picture is required.
--deny     one regular expression a line: private words to refuse (names, hosts,
           customers, working notes). Keep that file outside the repository. A line
           that is the review pipeline's name itself, hyphenated, also matches it
           with an underscore and run together.
--text     check one commit message or comment, whole, with the leak rules alone.
--name     check the name of a file the pull request adds or renames, with "-", "_",
           "/" and "." read as spaces: P3 to P6, and for a name that is not a
           document's, P4 with the identity words alone.
--doc      check the text of a document the pull request adds: P3 to P6. A document
           may name a path, so P1 is left out of both.
--kind     print "document" when the path names a document, whose text --doc checks,
           and "file" otherwise.
--tree     check the path and text of every file git tracks in the current folder for
           the review pipeline's name: P7. The name comes from the --deny list, and a
           match counts only when its sha256 is one KEPT_OUT holds, so the repository
           never spells it and other denied words are left to the rules above.
Exit status 0 when every line passes. The rules are in docs/commit-and-title-rules.md.

The review pipeline ends a description with its own block between appendix markers,
"<!-- NAME-pr-appendix:v1 sha256=... -->" and "<!-- /NAME-pr-appendix:v1 -->", where
NAME is the pipeline's own, known by its sha256 in KEPT_OUT, and the author may not
edit inside it. Style rules skip that block; the LEAK rules (local paths, internal
words, denied words, words for who asked for, wrote or ran a change, a choice told as
who made it, and pasted instruction text) judge the whole text, the block included.
Only one block is skipped: it must end the description and match its own sha256, so
markers that are malformed, repeated, unmatched, named apart or for another name,
followed by text or edited are judged as plain text.
"""
import argparse, hashlib, os, re, subprocess, sys

TYPES = "feat|fix|perf|refactor|docs|test|build|ci|chore|revert"
SCOPES = "engine|intent|term|cli|mcp|net|omni|claude|codex|opencode|pi|install|release|docs|deps|adr|ci"
VAGUE = r"\b(improve|improvements|update|updates|various|misc|stuff|tweak|polish|cleanup|minor|some|better)\b"
INTERNAL = r"\b(painter|second screen|ground tracking|oracle|mutant)\b|ADR-\d|[A-Z]\w+::\w+"
PATHS = r"(/Users/|/Volumes/|/private/|/var/folders/|/tmp/|/home/)[\w.<]"
PROCESS = (r"\b(this text|earlier (text|head|push)|at this head|round \d|rebased? (on|onto)|stacked on|on top of https)")
HEADS = ["Problem", "Change", "Verification", "Risk"]
# Words that name the people, agents and models behind a change rather than the change:
# who asked, which helper or model wrote it, and a home folder outside a code span. The
# coding tools Tiles draws in (Claude Code, Codex, OpenCode, Pi) pass by name; only a line
# that opens by saying one made the change counts, as trailers, badges and footers do.
# Names of private hosts, folders and tools belong in the --deny list. Text in backticks
# or a code block is left out, and so are the code senses in ALLOWED (a file's owner, a
# worker thread, an author association value). A chart's lanes are no agent's, so "lane"
# counts only beside a word that makes it one.
# A file name's words may be a code sense too, so P4 holds a name that is no document's to
# IDENTITY alone: worker and lane name modules as often as they name agents.
IDENTITY = (r"\b(?:owner(?:['’]s|s)?|captain(?:['’]s|s)?)\b"
            r"|(?<![\w~/])~/\.?[\w-]+(?:[./]+[\w-]+)*"
            r"|^co-authored-by:|^[ \t]*(?:[^\w\s][ \t]*)*(?:built|generated|made|written|drafted|authored|created) (?:with|by|using) \[?"
            r"(?:claude(?: code)?|codex|opencode|pi|chatgpt|copilot|cursor|gemini|an? (?:ai|agent|model))\b"
            r"|\bclaude[- ](?:opus|sonnet|haiku|fable)\b|\b(?:opus|sonnet|haiku|fable) \d|\bgpt-\d|\bpi agent\b")
WHO = re.compile(r"\bworkers?\b|\b(?:ship|scout|my|our|sibling) lanes?\b"
                 r"|\blanes?(?= (?:ids?|names?|workers?|status|notes?|pushed|opened)\b)|" + IDENTITY, re.I | re.M)
NAMED = re.compile(IDENTITY, re.I | re.M)
ASSOCIATION = "OWNER|MEMBER|COLLABORATOR|CONTRIBUTOR|FIRST_TIME_CONTRIBUTOR|NONE"
# A wrapped line may break a code sense in two, so "\s+" stands between its words.
ALLOWED = re.compile(r"\bfile\s+owners?\b|\bowner(?:-|\s+)only\b|\bnetwork(?:-|\s+)owners?\b|\bcodeowners\b|<owner>|\bowner/repo\b"
                     r"|\bowners?\s+(?:column|field)s?\b|\bowners?,\s+members?\b|\b(?:web|service)\s+workers?\b|\bworker\s+threads?\b"
                     r"|\bonly\s+its\s+owners?\s+can\b|\bdocumented\s+owners?\b|\bworker\s+(?:requests?|process(?:es)?|pools?)\b|\bbackground\s+workers?\b"
                     rf"|(?-i:\b(?:{ASSOCIATION})\b)|\bauthor(?:_|\s+)association(?:\s+is|\s+of|:|=)?\s*(?:{ASSOCIATION})\b", re.I)
# A choice is written as the fact it produced, not as who made it.
CHOSE = re.compile(r"(?:\bI|\b[Ww]e)(?:['’](?:ve|d)| have| had)?(?: (?:then|also|first|later|already|just|finally))?"
                   r" (?:picked|chose|chosen|decided|asked|agreed|opted|went with|settled on|preferred|wanted)\b"
                   r"|\b(?:[Mm]y|[Oo]ur) (?:decision|choice|call)\b")
# Instruction text pasted in as it was given: an "Intent" or "User intent" heading or
# label, or the markers around a user's intent.
PASTED = re.compile(r"^#{1,6}[ \t]+(?:user[ \t]+)?intent[ \t]*:?[ \t]*$|^(?:user[ \t]+)?intent:|\b(?:begin|end) user intent\b",
                    re.I | re.M)
# Rules that refuse a leak run on the whole description; every other rule is a style rule.
LEAK = {"T5", "P1", "P3", "P4", "P5", "P6"}
# The appendix markers, which carry the pipeline's name: matched by their shape and the
# name's sha256, so the repository does not spell it. The closing marker repeats the
# opening one's name.
MARK = r"([a-z][a-z0-9-]*)-pr-appendix:v1"
APPENDIX = re.compile(rf"^<!-- {MARK} sha256=([0-9a-f]{{64}}) -->\r?\n(.*?)\r?\n<!-- /\1-pr-appendix:v1 -->\s*\Z",
                      re.S | re.M)
# The sha256 of each spelling, lowercased, of the review pipeline's name, which no
# tracked file or file name may hold: hyphenated, run together and with an underscore.
KEPT_OUT = frozenset({
    "7c54ce7909371ad25942beb9605e46e93e72635a7b6b3b53c9f6a458e942424c",
    "057ade03340cb8b82134a61fe9f0b887e66aec3c0c18fac2901b1ec29e078036",
    "6019a035187e12db29617fdf634452d16bf261911b3fb3aa33ae5438d1dafd04",
})

def kept(word):
    """Whether `word`, lowercased, is a spelling of the review pipeline's name."""
    return hashlib.sha256(word.lower().encode()).hexdigest() in KEPT_OUT

def denied(lines):
    """The --deny patterns from the list's lines. A line that is the pipeline's name itself
    becomes a pattern that also matches it with an underscore or run together."""
    return [re.escape(l.lower()).replace(r"\-", "[-_]?") if kept(l) else l for l in lines]

def authored(body):
    """The description without the pipeline's appendix, or all of it when there is none."""
    m = APPENDIX.search(body)
    if not m or not kept(m.group(1)) or sum(map(kept, re.findall(MARK, body))) != 2:
        return body
    inner = m.group(3).replace("\r\n", "\n").strip()
    return body[:m.start()] if hashlib.sha256(inner.encode()).hexdigest() == m.group(2) else body

def prose(body):
    b = re.sub(r"<!--.*?-->", "", body, flags=re.S)
    return b, re.sub(r"<details>.*?</details>", "", b, flags=re.S)

def unquoted(text):
    """`text` without code blocks, code spans and the code senses of WHO's words."""
    text = re.sub(r"^ {0,3}(```|~~~).*?^ {0,3}\1[^\n]*$", "", text, flags=re.S | re.M)
    return ALLOWED.sub("code", re.sub(r"`[^`\n]+`", "code", text))

def found(pattern, text):
    hits = {m.group(0).lower() for m in pattern.finditer(unquoted(text))}
    # Text that names a worker thread means that thread by "the worker" further on.
    if re.search(r"\bworker\s+threads?\b", text, re.I):
        hits -= {"worker", "workers"}
    return sorted(hits)

def leaks(text, deny, who=WHO):
    """The leak rules a commit message or a comment is held to: P1, P3, P4, P5 and P6."""
    r = []
    def t(rule, ok, why=""): r.append((rule, bool(ok), why))
    t("P1 no local path", not re.search(PATHS, text), str([x.group(0) for x in re.finditer(PATHS, text)][:3]))
    hits = [d for d in deny if re.search(d, text, re.I)]
    t("P3 no denied word", not hits, str(len(hits)) + " hit")
    who = found(who, text)
    t("P4 no word for who asked, wrote or ran it", not who, ", ".join(who))
    chose = found(CHOSE, text)
    t("P5 a choice is stated as its result, not as who chose", not chose, ", ".join(chose))
    pasted = found(PASTED, text)
    t("P6 no pasted instruction text", not pasted, ", ".join(pasted))
    return r

def is_document(path):
    """Whether a file is a document: anything under docs/, a .md file, a README or a CHANGELOG."""
    return path.startswith("docs/") or path.endswith(".md") or path.rsplit("/", 1)[-1].startswith(("README", "CHANGELOG"))

def named(path, deny):
    """The leak rules the name of a file the pull request adds or renames is held to: P3 to
    P6, with P4 reading the identity words alone in a name that is not a document's."""
    words = re.sub(r"[-_/.]+", " ", path)
    hits = [d for d in deny if re.search(d, path, re.I) or re.search(d, words, re.I)]
    who = WHO if is_document(path) else NAMED
    return [("P3 no denied word", not hits, str(len(hits)) + " hit")] + [x for x in leaks(words, (), who) if x[0][:2] in ("P4", "P5", "P6")]

def document(text, deny):
    """The leak rules the text of a document the pull request adds is held to: P3 to P6."""
    return [x for x in leaks(text, deny) if x[0][:2] != "P1"]

def kept_out(text, deny):
    """The spans of `text` where a --deny word matches a name KEPT_OUT holds."""
    return sorted({m.span() for d in deny for m in re.finditer(d, text, re.I) if kept(m.group(0))})

def tree(root, deny):
    """P7: no file git tracks under `root` holds a name KEPT_OUT holds, in its path or its
    text. A link is read as its target; a file with a NUL byte by its path alone. A path
    is reported with the name written as <name>, so a public log does not spell it."""
    listed = subprocess.run(["git", "-C", root, "ls-files", "-z"], check=True, capture_output=True).stdout
    bad = []
    for path in (p.decode("utf-8", "surrogateescape") for p in listed.split(b"\0") if p):
        full, data = os.path.join(root, path), b""
        if os.path.islink(full):
            data = os.readlink(full).encode("utf-8", "surrogateescape")
        elif os.path.isfile(full):
            with open(full, "rb") as f:
                data = f.read()
        text = "" if b"\0" in data else data.decode("utf-8", "replace")
        named_in, n = kept_out(path, deny), len(kept_out(text, deny))
        if named_in or n:
            shown = path
            for start, end in reversed(named_in):
                shown = shown[:start] + "<name>" + shown[end:]
            bad.append(f"{shown}: {len(named_in) + n}")
    return [("P7 no tracked file names the review pipeline", not bad, "; ".join(bad[:20]))]

def check(title, body, visual=False, deny=()):
    whole, kept = rules(title, body, visual, deny), authored(body)
    if kept == body:
        return whole
    style = rules(title, kept, visual, deny)
    return [w if w[0].split()[0] in LEAK else s for w, s in zip(whole, style)]

def rules(title, body, visual, deny):
    full, open_ = prose(body)
    r = []
    def t(rule, ok, why=""): r.append((rule, bool(ok), why))
    m = re.match(rf"^({TYPES})\((?:{SCOPES})(?:,(?:{SCOPES}))*\)!?: (.+)$", title)
    s = m.group(2) if m else re.sub(r"^\w+(\([^)]*\))?!?: ", "", title)
    t("T1 type(scope): summary, scope from the list", m, title)
    t("T2 72 characters or fewer", len(title) <= 72, str(len(title)))
    t("T3 summary starts lower case, no full stop", re.match(r"[a-z`]", s) and not s.endswith("."), s)
    t("T4 no vague word", not re.search(VAGUE, s, re.I), s)
    t("T5 no internal word, record number or symbol", not re.search(INTERNAL, s), s)
    t("T6 one outcome (no semicolon, at most one 'and')", ";" not in s and len(re.findall(r"\band\b", s)) <= 1, s)
    got = [h.strip() for h in re.findall(r"^##\s+(.+)$", open_, re.M)]
    t("B1 headings are Problem, Change, Verification, Risk in order",
      [h for h in got if h in HEADS] == HEADS and set(got) <= set(HEADS), ", ".join(got))
    n = len(re.sub(r"\[([^\]]*)\]\([^)]*\)|!\[[^\]]*\]\([^)]*\)|<img[^>]*>", r"\1", open_).split())
    t("B2 60 to 500 words outside <details>", 60 <= n <= 500, f"{n} words")
    first = re.search(r"## Problem\s+(.+?)(?:\n\n|\n##|\Z)", open_, re.S)
    t("B3 problem opens in 60 words or fewer", first and len(first.group(1).split()) <= 60,
      str(len(first.group(1).split())) if first else "no Problem text")
    ver = re.search(r"## Verification(.+?)(?:\n## |\Z)", full, re.S); v = ver.group(1) if ver else ""
    t("B4 verification names a command or steps", re.search(r"`[^`]+`|^\s*\d+\. ", v, re.M))
    t("B5 verification gives an observed result", re.search(r"\d", v) or re.search(r"!\[|<img", v))
    t("B6 verification says what was not checked", re.search(r"^\**Not checked:?\**:? ", v, re.M))
    t("B7 bug fix says its test fails without the change",
      not title.startswith("fix") or re.search(r"fails? (without|before|on main)|failed (without|before|on main)|No test:", v))
    pic = re.search(r"!\[[^\]]{8,}\]\(|<img[^>]+alt=\"[^\"]{8,}\"|<video|\.(mp4|webm)", full)
    t("B8 before and after pictures with alt text", not visual or (pic and re.search(r"before", full, re.I) and re.search(r"after", full, re.I)))
    t("B9 risk has a level and how to undo it",
      re.search(r"\*\*Level:\*\* (Low|Medium|High)", full) and re.search(r"revert|undo|switch off", full, re.I))
    t("B10 links an issue or says why none", re.search(r"(Fixes|Closes|Refs) #\d+|No issue: ", full))
    t("P1 no local path", not re.search(PATHS, full), str([x.group(0) for x in re.finditer(PATHS, full)][:3]))
    t("P2 no working notes", not re.search(PROCESS, full, re.I), str([x.group(0) for x in re.finditer(PROCESS, full, re.I)][:3]))
    hits = [d for d in deny if re.search(d, title + "\n" + full, re.I)]
    t("P3 no denied word", not hits, str(len(hits)) + " hit")
    # Comments count here: the pipeline's appendix and a pasted note hide in them.
    r += [x for x in leaks(title + "\n" + body, ()) if x[0][:2] in ("P4", "P5", "P6")]
    return r

if __name__ == "__main__":
    a = argparse.ArgumentParser(); a.add_argument("--title"); a.add_argument("--body"); a.add_argument("--text")
    a.add_argument("--name"); a.add_argument("--doc"); a.add_argument("--kind"); a.add_argument("--visual", action="store_true"); a.add_argument("--deny")
    a.add_argument("--tree", action="store_true")
    o = a.parse_args()
    pr = o.title is not None or o.body is not None
    if [o.text is not None, o.name is not None, o.doc is not None, o.kind is not None, o.tree, pr].count(True) != 1 \
            or pr and (o.title is None or o.body is None):
        a.error("give --title and --body, --text, --name, --doc, --kind or --tree")
    if o.kind is not None:
        print("document" if is_document(o.kind) else "file")
        sys.exit(0)
    deny = denied(l.strip() for l in open(o.deny) if l.strip()) if o.deny else []
    if o.tree:
        res = tree(".", deny)
    elif o.text is not None:
        res = leaks(open(o.text).read(), deny)
    elif o.name is not None:
        res = named(o.name, deny)
    elif o.doc is not None:
        res = document(open(o.doc, encoding="utf-8", errors="replace").read(), deny)
    else:
        res = check(o.title, open(o.body).read(), o.visual, deny)
    for rule, ok, why in res: print(("PASS " if ok else "FAIL ") + rule + ("" if ok or not why else f"  [{why}]"))
    sys.exit(0 if all(ok for _, ok, _ in res) else 1)
