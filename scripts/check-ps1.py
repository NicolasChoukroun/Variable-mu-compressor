#!/usr/bin/env python3
"""A pre-flight for the PowerShell scripts, for a machine without PowerShell.

The build scripts are edited where there is no PowerShell, so a syntax error in
`buildwin.ps1` is only discovered when someone runs it on Windows. Two classes of
error have actually reached a release that way:

  * a helper named `Git` that ran `& git` resolved to *itself* and overflowed the
    call stack (fixed by naming it `Invoke-Git` and running the resolved path);
  * `"first push of $branch: setting"` -- PowerShell reads `$branch:` as a
    drive-qualified variable and refuses to parse the file.

Neither is visible to a bracket counter. This checks for the ones that have bitten,
plus the bracket and quote balance that is cheap to verify:

  1. `$name:` inside a double-quoted string, where `name` is not a real scope prefix
     (`$env:`, `$global:`, `$script:` ...). Write `${name}:` instead.
  2. Unbalanced `()`, `[]`, `{}` outside strings and comments.
  3. An unterminated string or block comment.
  4. A function whose name is also a command it calls (the recursion trap):
     `function Foo { ... & Foo ... }`.
  5. `Get-Content` without `-Encoding`, and `Set-Content`/`Out-File -Encoding UTF8`.
     On Windows PowerShell 5.1 the first decodes a UTF-8 file as ANSI (every em dash
     becomes mojibake) and the second writes a BOM; used together they destroy the
     file they are trying to edit.
  6. A string that ends in a backslash with a word character right after it --
     `"does `include_str!(\\"ui.html\\")`."`. PowerShell 5.1 has no backslash escapes,
     so that `\"` closes the string; `ui.html` is parsed as code and the rest of the
     line cascades into "missing closing '}'" errors a hundred lines later. (It
     reached a release that way.) A trailing `\` in `"staging into binaries\"` is
     fine, which is why this is keyed on what follows the quote, not on the `\"`.

It is not a parser and does not claim to be. It is what can be checked here.

    python scripts/check-ps1.py            # every .ps1 in the project
    python scripts/check-ps1.py file.ps1   # just one

Exit code 1 when anything is wrong, so it can gate a build.
"""
import pathlib
import re
import sys

# The only names PowerShell accepts before a colon.
SCOPE_PREFIXES = {
    "env", "global", "script", "local", "private", "using", "variable", "workflow",
}

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT = [
    "buildwin.ps1", "buildweb.ps1", "buildmac.ps1", "buildunix.ps1", "commit.ps1",
    "scripts/ftp-changed.ps1", "scripts/release-artifacts.ps1",
    "scripts/release-packaging.ps1", "scripts/build-remote.ps1",
]


def check_encoding(name: str, source: str) -> list[str]:
    """Catch the two encoding calls that together destroy a UTF-8 file."""
    problems: list[str] = []
    for lineno, line in enumerate(source.splitlines(), 1):
        code = line
        stripped = line.lstrip()
        if stripped.startswith("#"):
            continue                    # a comment: nothing runs
        if re.search(r"\bGet-Content\b", code, re.I) and not re.search(
            r"-Encoding\s+\w+", code, re.I
        ):
            problems.append(
                f"{name}:{lineno}: Get-Content without -Encoding -- PowerShell 5.1 "
                f"reads a UTF-8 file as ANSI and turns every em dash into mojibake; "
                f"add `-Encoding UTF8`"
            )
        if re.search(r"\b(Set-Content|Add-Content|Out-File)\b", code, re.I) and re.search(
            r"-Encoding\s+UTF-?8\b", code, re.I
        ):
            problems.append(
                f"{name}:{lineno}: -Encoding UTF8 writes a BOM on PowerShell 5.1 -- "
                f"use [System.IO.File]::WriteAllText with UTF8Encoding($false)"
            )
    return problems


def check_trailing_backslash(
    name: str, line: int, body: str, source: str, close: int, quote: str
) -> list[str]:
    """A string that ends in a backslash, with a word character right after it.

    PowerShell has no backslash escapes, so `"a\\"` is a string containing `a\` and
    whatever follows is code again. When the author meant a literal quote -- the
    `\\"` in `"does include_str!(\\"ui.html\\")` -- the text left outside the string
    is prose, and that is what this looks for. A genuine trailing backslash is
    followed by `)`, `,`, `+`, a space or the end of the line, so those stay quiet.
    """
    if not body.endswith("\\"):
        return []
    nxt = source[close + 1: close + 2]
    if not nxt or not re.match(r"[A-Za-z0-9_$]", nxt):
        return []
    return [
        f"{name}:{line}: this string ends in a backslash and {nxt!r} follows -- "
        f"PowerShell has no backslash escapes, so the string closed at that quote and "
        f"the rest of the line is read as code; a literal {quote} inside a string is "
        f"written `{quote} or {quote}{quote}, not \\{quote}"
    ]


def check(path: pathlib.Path) -> list[str]:
    try:
        source = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return []                       # not every project has every script
    problems: list[str] = []
    name = path.name
    i, n, line = 0, len(source), 1
    stack: list[tuple[str, int]] = []

    while i < n:
        c = source[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        # --- block comment ---
        if source.startswith("<#", i):
            end = source.find("#>", i + 2)
            if end < 0:
                problems.append(f"{name}:{line}: unterminated <# comment")
                break
            line += source.count("\n", i, end)
            i = end + 2
            continue
        # --- line comment ---
        if c == "#":
            while i < n and source[i] != "\n":
                i += 1
            continue
        # --- single-quoted string: everything literal, '' escapes a quote ---
        if c == "'":
            start_line = line
            j = i + 1
            while j < n:
                if source[j] == "'":
                    if j + 1 < n and source[j + 1] == "'":
                        j += 2
                        continue
                    break
                if source[j] == "\n":
                    line += 1
                j += 1
            if j >= n:
                problems.append(f"{name}:{line}: unterminated single-quoted string")
                break
            problems += check_trailing_backslash(
                name, start_line, source[i + 1:j], source, j, "'"
            )
            i = j + 1
            continue
        # --- double-quoted string: a backtick escapes the next character ---
        if c == '"':
            start_line = line
            j = i + 1
            while j < n:
                if source[j] == "`":
                    j += 2
                    continue
                if source[j] == '"':
                    break
                if source[j] == "\n":
                    line += 1
                j += 1
            if j >= n:
                problems.append(f"{name}:{start_line}: unterminated double-quoted string")
                break
            body = source[i + 1:j]
            for m in re.finditer(r"\$([A-Za-z_][A-Za-z0-9_]*):", body):
                if m.group(1) not in SCOPE_PREFIXES:
                    problems.append(
                        f"{name}:{start_line}: ${m.group(1)}: is parsed as a drive "
                        f"reference -- write ${{{m.group(1)}}}: instead"
                    )
            problems += check_trailing_backslash(name, line, body, source, j, '"')
            i = j + 1
            continue
        # --- brackets ---
        if c in "([{":
            stack.append((c, line))
        elif c in ")]}":
            want = {")": "(", "]": "[", "}": "{"}[c]
            if not stack or stack[-1][0] != want:
                problems.append(f"{name}:{line}: stray {c}")
            else:
                stack.pop()
        i += 1

    for bracket, opened_at in stack:
        problems.append(f"{name}:{opened_at}: unclosed {bracket}")

    problems += check_encoding(name, source)

    # --- a function that calls itself ---
    # PowerShell looks for a function before an external command and ignores case, so
    # `function Git { & git ... }` recurses until the stack overflows.
    for m in re.finditer(r"(?im)^([ \t]*)function\s+([\w-]+)[^{]*\{", source):
        indent, fn = len(m.group(1)), m.group(2)
        # The body runs to the next line indented no deeper than the declaration. A
        # nested function is indented, so the body must not be taken to run to the end
        # of the enclosing function -- that made every later call look like recursion.
        body_start = m.end()
        nxt = None
        for line_m in re.finditer(r"(?m)^([ \t]*)\S", source[body_start:]):
            if len(line_m.group(1)) <= indent:
                nxt = line_m
                break
        body = source[body_start: body_start + (nxt.start() if nxt else len(source))]
        if re.search(r"&?\s*" + re.escape(fn) + r"\b(?!\s*\{)", body, re.I):
            problems.append(
                f"{name}: the function `{fn}` appears to call itself; PowerShell "
                f"resolves a function before an external command of the same name "
                f"(and ignores case), so this recurses until the call stack overflows"
            )
    return problems


def main() -> None:
    if len(sys.argv) > 1:
        targets = [pathlib.Path(a) for a in sys.argv[1:]]
    else:
        targets = [ROOT / rel for rel in DEFAULT]

    problems: list[str] = []
    checked = 0
    for path in targets:
        if not path.is_file():
            continue
        checked += 1
        problems += check(path)

    if problems:
        print("PowerShell pre-flight found problems:\n")
        for p in problems:
            print("  " + p)
        print()
        sys.exit(1)

    print(f"PowerShell pre-flight: {checked} script(s), no problems found.")


if __name__ == "__main__":
    main()
