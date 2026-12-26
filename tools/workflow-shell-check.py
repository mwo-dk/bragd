#!/usr/bin/env python3
r"""Checks the shell scripts in .github/workflows and .github/actions before any of them runs (CI,
docs job).

Every `run:` block goes through `bash -n` and shellcheck, and so
does every script inside a `bash -c '…'` / `sh -c '…'` in them: an apostrophe in a comment there
once broke a job only after a long container start. A double-quoted `bash -c "…"` is
checked as the inner shell gets it: the outer shell's escapes (\$ \" \\ \`) undone and its own
expansions ($VER, $(…), ${…}, `…`) a plain word. `${{ … }}` expressions stand in as a plain word.
A step with `shell: pwsh` is skipped; every other step is bash.

And no token that can write in a job that builds: a job running cargo, npm, npx, tauri, nix,
flatpak-builder, a container image (docker, podman, buildah) or a BSD virtual machine (also inside a packaging/ or tools/ script it runs) runs
every dependency's build scripts, macros and install scripts, on a machine all its steps share, so
it must have no `write` permission (none given counts as write) and no `secrets.*` but the read-only GITHUB_TOKEN (a signing certificate is as bad as a token); an image build holds no secret, no github.token and no registry login at
all. Builds hand their files on as artifacts to a job that builds nothing. Checked against the fixtures in
tools/fixtures/workflows/ first, so the check can fail.

And no engine image fetches its evaluation network unchecked: a packaging/images Dockerfile that
runs a Stockfish-style `make build`, `make net` or `make profile-build` (which download the network
when it is missing, checked only by the start of its name) must first check a network file
(.nnue, .nn, .net) against its full SHA-256 with `sha256sum -c`, or say `nnue=no`; and then run
that make as `RUN --network=none`, so a network a later version names, and the Dockerfile does not
fetch, fails the build instead of downloading. Checked against tools/fixtures/images/ first.

Prints `file:line: …` for each fault, exits 1 on any.

    python3 tools/workflow-shell-check.py [workflow.yml …]
        (default: .github/workflows/*.yml and .github/actions/*/action.yml)

Needs shellcheck (preinstalled on GitHub's Ubuntu runners). Plain text parsing, no YAML library:
only block scalars (`run: |`) and one-line values are read, which is all the workflows use.
"""
import re
import shlex
import subprocess
import sys
from pathlib import Path

KEY = re.compile(r"^(\s*)(- )?(run):[ \t]*(.*)$")
EXPR = re.compile(r"\$\{\{.*?\}\}")
INNER = re.compile(r"\b(?:bash|sh)\s+(?:-[a-zA-Z]+\s+)*-[a-zA-Z]*c\s+['\"]")
# Off in every script: SC2016 ($ in single quotes is what `bash -c '…'` is for), SC1091 (sourced
# files are not followed), and style: SC2129, SC2034 (a retry loop's unused `i`), SC2155 (a step
# fails on its own line anyway), SC2174 (mkdir -m -p of one folder).
EXCLUDE = "SC2016,SC1091,SC2129,SC2034,SC2155,SC2174"


def step_shell(lines: list[str], at: int, indent: int) -> str:
    """The `shell:` key next to line `at` in the same step (same indent), or ''."""
    for rng in (range(at - 1, -1, -1), range(at + 1, len(lines))):
        for i in rng:
            line = lines[i]
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            ind = len(line) - len(line.lstrip())
            if ind < indent - 2 or (ind == indent - 2 and not line.lstrip().startswith("- ")):
                break
            if ind == indent and (m := re.match(r"\s*shell:\s*(\S+)", line)):
                return m.group(1)
            if ind == indent - 2:  # this step's `- ` line: no further back
                if (m := re.match(r"\s*- shell:\s*(\S+)", line)):
                    return m.group(1)
                break
    return ""


def blocks(path: Path):
    """(first line number, script) for each run block of a workflow or composite action."""
    lines = path.read_text(encoding="utf-8").split("\n")
    for i, line in enumerate(lines):
        m = KEY.match(line)
        if not m or not m.group(4) or m.group(4).startswith("#"):
            continue
        indent = len(m.group(1)) + (2 if m.group(2) else 0)
        shell = step_shell(lines, i, indent)
        if shell.startswith("pwsh"):
            continue
        value = m.group(4)
        if value[0] in "|>":
            body = []
            for line2 in lines[i + 1:]:
                if line2.strip() and len(line2) - len(line2.lstrip()) <= indent:
                    break
                body.append(line2)
            while body and not body[-1].strip():
                body.pop()
            cut = min((len(b) - len(b.lstrip()) for b in body if b.strip()), default=0)
            yield i + 2, "\n".join(b[cut:] for b in body) + "\n"
        else:
            value = re.sub(r"\s+#.*$", "", value)
            if value[0] == "'" and value.endswith("'"):
                value = value[1:-1].replace("''", "'")
            elif value[0] == '"' and value.endswith('"'):
                value = value[1:-1].replace('\\"', '"')
            yield i + 1, value + "\n"


def outer_expanded(s: str) -> str:
    """The text of a double-quoted string `s` (from just after its `"`) as the command it starts
    gets it: backslash escapes undone, each outer expansion a plain word. ValueError when it
    does not close."""
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == '"':
            return "".join(out)
        if c == "\\" and i + 1 < len(s) and s[i + 1] in '$`"\\\n':
            out.append("" if s[i + 1] == "\n" else s[i + 1])
            i += 2
            continue
        if c == "`":
            end = s.find("`", i + 1)
            if end < 0:
                break
            out.append("OUTER")
            i = end + 1
            continue
        if c == "$" and i + 1 < len(s):
            nxt = s[i + 1]
            if nxt in "({":
                close, depth, j = ")" if nxt == "(" else "}", 0, i + 1
                while j < len(s):
                    depth += s[j] == nxt
                    depth -= s[j] == close
                    if depth == 0:
                        break
                    j += 1
                if j == len(s):
                    break
                out.append("OUTER")
                i = j + 1
                continue
            if (m := re.match(r"[A-Za-z_][A-Za-z0-9_]*|[0-9@*#?$!-]", s[i + 1:])):
                out.append("OUTER")
                i += 1 + m.end()
                continue
        out.append(c)
        i += 1
    raise ValueError("No closing quotation")


def inner(script: str):
    """(line offset, script) for each `bash -c '…'` / `sh -c '…'` / `bash -c "…"` inside a script."""
    for m in INNER.finditer(script):
        if script[m.end() - 1] == '"':
            try:
                yield script.count("\n", 0, m.start()), outer_expanded(script[m.end():]), None
            except ValueError as e:
                yield script.count("\n", 0, m.start()), None, str(e)
            continue
        lex = shlex.shlex(script[m.end() - 1:], posix=True)
        lex.whitespace_split = True
        lex.commenters = ""
        try:
            text = lex.get_token()
        except ValueError as e:  # no closing quote: bash -n of the outer script says so too
            yield script.count("\n", 0, m.start()), None, str(e)
            continue
        yield script.count("\n", 0, m.start()), text, None


def check(where: str, script: str, dialect: str) -> list[str]:
    """`bash -n` and shellcheck faults, as `where+line: text`."""
    file, first = where.rsplit(":", 1)
    first = int(first)
    script = EXPR.sub("GH_EXPR", script)
    faults = []
    r = subprocess.run(["bash", "-n"], input=script, capture_output=True, text=True)
    for e in r.stderr.splitlines():
        n = re.search(r"line (\d+):", e)
        faults.append(f"{file}:{first + int(n.group(1)) - 1 if n else first}: bash -n: {e}")
    r = subprocess.run(["shellcheck", "-s", dialect, "-S", "warning", "-e", EXCLUDE, "-f", "gcc", "-"],
                       input=script, capture_output=True, text=True)
    for e in r.stdout.splitlines():
        if (n := re.match(r"-:(\d+):\d+: (.*)$", e)):
            faults.append(f"{file}:{first + int(n.group(1)) - 1}: shellcheck: {n.group(2)}")
    return faults


BUILD = re.compile(r"""
    \bcargo\s+(?:\+\S+\s+)?(?:build|test|clippy|check|run|install|publish|doc|bench|nextest|llvm-cov|tauri)\b
  | \bnpm\s+(?:ci|install|i|run|test|exec|rebuild)\b | \bnpx\s | \btauri\s+build\b
  | \bnix\s+(?:build|develop|run|flake\s+check)\b | \bflatpak-builder\b
  | \buses:\s*(?:tauri-apps/tauri-action|vmactions/)""", re.X)
IMAGE = re.compile(r"""
    \b(?:docker|podman)\s+(?:buildx\s+)?(?:build|bake)\b | \b(?:docker|podman)[\s-]compose\s+build\b
  | \bbuildah\s+(?:bud|build|from|run)\b | \buses:\s*(?:docker/build-push-action|docker/bake-action|redhat-actions/buildah-build)""", re.X)
# An image build may not even hold a read-only token: no secret, no github.token, no registry login.
REACH = re.compile(r"\bsecrets\.\w+|\bgithub\.token\b|\b(?:docker|podman|buildah|skopeo|helm|oras|crane)\s+login\b|\buses:\s*docker/login-action")
SECRET = re.compile(r"\bsecrets\.(?!GITHUB_TOKEN\b)\w+")
SCRIPT = re.compile(r"\b(?:packaging|tools)/[\w./-]+\.(?:sh|py)\b")


def uncommented(lines: list[str]) -> str:
    return "\n".join(re.sub(r"(^|\s)#.*$", "", x) for x in lines)


def builds(text: str) -> str:
    """What in a job's text builds, directly or in a repository script it runs, or ''."""
    for rx in (BUILD, IMAGE):
        if (m := rx.search(text)):
            return m.group(0).strip()
        for path in SCRIPT.findall(text):
            f = Path(path)
            if f.is_file() and (m := rx.search(uncommented(f.read_text(encoding="utf-8").split("\n")))):
                return f"{path}: {m.group(0).strip()}"
    return ""


def permissions(lines: list[str], indent: int) -> str | None:
    """The `permissions:` key at `indent` among `lines` (its value and block), or None."""
    for i, line in enumerate(lines):
        if (m := re.match(rf"^ {{{indent}}}permissions:(.*)$", line)):
            body = [m.group(1)]
            for x in lines[i + 1:]:
                if x.strip() and len(x) - len(x.lstrip()) <= indent:
                    break
                body.append(x)
            return uncommented(body)
    return None


def token_faults(path: Path) -> list[str]:
    """`file:line: …` for each job that builds while it holds a token that can write."""
    lines = path.read_text(encoding="utf-8").split("\n")
    if "jobs:" not in lines:
        return []
    at = lines.index("jobs:")
    top = lines[:at]
    workflow = permissions(top, 0)
    starts = [i for i in range(at + 1, len(lines)) if re.match(r"^  [\w-]+:\s*$", lines[i])]
    faults = []
    for n, i in enumerate(starts):
        job = lines[i:starts[n + 1] if n + 1 < len(starts) else len(lines)]
        what = builds(uncommented(job))
        if not what:
            continue
        perms = permissions(job, 4)
        perms = workflow if perms is None else perms
        name = job[0].strip().rstrip(":")
        if perms is None:
            faults.append(f"{path}:{i + 1}: job {name} builds ({what}) with no permissions given, so possibly write")
        elif re.search(r"\bwrite", perms):
            faults.append(f"{path}:{i + 1}: job {name} builds ({what}) with a token that can write: build without it, upload from a job that builds nothing")
        if (m := SECRET.search(uncommented(top + job))):
            faults.append(f"{path}:{i + 1}: job {name} builds ({what}) with {m.group(0)} in reach")
        elif IMAGE.search(what) and (m := REACH.search(uncommented(top + job))):
            faults.append(f"{path}:{i + 1}: job {name} builds an image ({what}) with {m.group(0).strip()} in reach: push from a job that builds nothing")
    return faults


NET_MAKE = re.compile(r"\bmake\b[^&|;]*?\s(?:build|net|profile-build)(?=\s|$)")
NET_SUM = re.compile(r"\b[0-9a-f]{64}\s+\S+\.(?:nnue|nn|net)\"?\s*\|\s*sha256sum\s+-c\b")


def net_faults(path: Path) -> list[str]:
    """`file:line: …` for each make in a Dockerfile that may download a network: with no full
    digest checked first, or, with one, in a RUN that has the network on (after a bump the source
    may name a network the Dockerfile does not fetch, and make would fetch it unchecked)."""
    text = path.read_text(encoding="utf-8")
    checked = NET_SUM.search(text)
    lines = text.split("\n")
    faults, run = [], ""
    for i, line in enumerate(lines):
        if line.lstrip().startswith("#"):
            continue
        if i == 0 or not lines[i - 1].rstrip().endswith("\\"):
            run = line  # an instruction's first line; the lines after a trailing \ continue it
        if not (m := NET_MAKE.search(line)) or "nnue=no" in line[m.start():]:
            continue
        if not checked:
            faults.append(f"{path}:{i + 1}: make may download an evaluation network: put it in src/ first, checked by sha256sum -c against its full digest (or pass nnue=no)")
        elif not re.match(r"\s*RUN\s+(?:--\S+\s+)*--network=none\b", run):
            faults.append(f"{path}:{i + 1}: make may download an evaluation network the Dockerfile does not fetch: run it as RUN --network=none")
    return faults


def main() -> int:
    # The double-quoted case: what a `bash -c "…"` inside a container step gets.
    assert outer_expanded('[ \\"\\$i\\" = 4 ] && v=$VER $(a "b") `c` ${D}\\\nx" tail') == '[ "$i" = 4 ] && v=OUTER OUTER OUTER OUTERx'
    files = [Path(a) for a in sys.argv[1:]] or sorted(Path(".github/workflows").glob("*.yml")) + sorted(Path(".github/actions").glob("*/action.yml"))
    assert sys.argv[1:] or Path(".github/actions/apt-install/action.yml") in files, "composite actions are checked"
    # The token check can fail: each bad fixture job is named, the good fixture passes.
    fixtures = Path(__file__).resolve().parent / "fixtures" / "workflows"
    bad = token_faults(fixtures / "token-bad.yml")
    for job in ("writes", "secret", "script", "unset", "action", "image", "imagetoken", "signing"):
        assert sum(f" job {job} builds " in x for x in bad) == 1, (job, bad)
    assert len(bad) == 8, bad
    assert token_faults(fixtures / "token-good.yml") == [], token_faults(fixtures / "token-good.yml")
    images = fixtures.parent / "images"
    assert len(net_faults(images / "net-bad.Dockerfile")) == 2, net_faults(images / "net-bad.Dockerfile")
    assert net_faults(images / "net-good.Dockerfile") == [], net_faults(images / "net-good.Dockerfile")
    online = net_faults(images / "net-online.Dockerfile")
    assert len(online) == 1 and ":7: " in online[0] and "--network=none" in online[0], online
    faults, count = [], 0
    if not sys.argv[1:]:
        for f in sorted(Path("packaging/images").glob("*/Dockerfile")):
            faults += net_faults(f)
    for f in files:
        faults += token_faults(f)
        for line, script in blocks(f):
            count += 1
            faults += check(f"{f}:{line}", script, "bash")
            for off, text, err in inner(script):
                if err:
                    faults.append(f"{f}:{line + off}: bash -c: {err}")
                    continue
                count += 1
                # The inner script runs in a container or VM: sh unless it says bash.
                dialect2 = "bash" if re.search(r"\bbash\s", script.split("\n")[off]) else "sh"
                faults += check(f"{f}:{line + off}", text, dialect2)
    for x in faults:
        print(x)
    print(f"workflow-shell-check: {count} scripts, {len(faults)} faults", file=sys.stderr)
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
