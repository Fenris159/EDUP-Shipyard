#!/usr/bin/env python3
"""Keeps a release's version and its notes the same everywhere. CHANGELOG.md has the notes, Cargo.toml the version.

  release.py write            puts the notes into the app managers' metainfo file
  release.py check [TAG]      fails when a version, the notes or the tag disagree
  release.py version          prints the version as people see it (1.0.0 is 1.0)
  release.py debian           prints the notes as a Debian package has them
  release.py notes FOLDER     prints the description of the GitHub release for the files in FOLDER
"""
import datetime
import email.utils
import hashlib
import html
import pathlib
import re
import sys
import textwrap

ROOT = pathlib.Path(__file__).resolve().parents[1]
METAINFO = ROOT / "packaging/io.github.fenris159.EDUP-Shipyard.metainfo.xml"
REPO = "https://github.com/Fenris159/EDUP-Shipyard"


def version():
    full = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), flags=re.M)[1]
    return full, re.sub(r"^(\d+\.\d+)\.0$", r"\1", full)


def changelog():
    text = (ROOT / "CHANGELOG.md").read_text()
    text = re.sub(r"^## Unreleased\n.*?(?=^## )", "", text, flags=re.M | re.S)
    parts = re.split(r"^## (\S+) \((\d{4}-\d\d-\d\d)\)\n", text, flags=re.M)[1:]
    found = [(v, day, notes.strip()) for v, day, notes in zip(*[iter(parts)] * 3)]
    if not found or len(found) != len(re.findall(r"^## ", text, flags=re.M)):
        sys.exit('CHANGELOG.md: every "## " heading has to be like "## 1.0 (2026-12-27)"')
    return found


def plain(text):
    """One paragraph or item without its Markdown."""
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", " ".join(text.split()))
    return re.sub(r"^#+ ", "", text.replace("**", ""))


def blocks(notes):
    return [plain(b) for b in re.split(r"\n(?=- )|\n\n+", notes) if b.strip()]


def markup(notes):
    """The notes in the few elements that app managers know."""
    out, items = [], []

    def flush():
        if items:
            out.append("<ul>\n" + "".join(f"          <li>{i}</li>\n" for i in items) + "        </ul>")
            items.clear()

    for text in blocks(notes):
        text = html.escape(text, quote=False)
        text = re.sub(r"`([^`]*)`", r"<code>\1</code>", text)
        if text.startswith("- "):
            items.append(text[2:])
        else:
            flush()
            out.append(f"<p>{text}</p>")
    flush()
    return "\n        ".join(out)


def metainfo():
    releases = "".join(
        f'    <release version="{v}" date="{day}">\n      <url type="details">{REPO}/releases/tag/v{v}</url>\n'
        f"      <description>\n        {markup(notes)}\n      </description>\n    </release>\n"
        for v, day, notes in changelog()
    )
    old = METAINFO.read_text()
    return old, re.sub(r"  <releases>\n.*?  </releases>\n", lambda _: f"  <releases>\n{releases}  </releases>\n", old, flags=re.S)


def check(tag=None):
    full, short = version()
    lock = re.search(r'name = "edup-shipyard"\nversion = "([^"]*)"', (ROOT / "Cargo.lock").read_text())[1]
    old, new = metainfo()
    for wrong, text in [
        (lock != full, f"Cargo.lock has {lock} and Cargo.toml {full}: run cargo update --workspace"),
        (changelog()[0][0] != short, f"CHANGELOG.md starts with {changelog()[0][0]}, and Cargo.toml says {short}"),
        (not changelog()[0][2], f"CHANGELOG.md has no notes for {short}"),
        (old != new, "the metainfo file has other notes than CHANGELOG.md: run tools/release.py write"),
        (tag and tag != f"v{short}", f"the tag is {tag}, and this is v{short}"),
        (tag and "\n## Unreleased\n" in (ROOT / "CHANGELOG.md").read_text(), "CHANGELOG.md still has notes under Unreleased"),
    ]:
        if wrong:
            sys.exit(text)


def debian():
    entries = changelog()
    for i, (v, day, notes) in enumerate(entries):
        print(f"edup-shipyard ({v}) stable; urgency=medium\n")
        for text in blocks(notes):
            print(textwrap.fill(text.removeprefix("- ").replace("`", ""), 78, initial_indent="  * ", subsequent_indent="    "))
        # Debian wants every version later than the one before it, also when both are of one day.
        earlier = sum(other == day for _, other, _ in entries[i + 1 :])
        date = datetime.datetime.fromisoformat(day + "T12:00:00+00:00") + datetime.timedelta(minutes=earlier)
        print(f"\n -- Fenris159 <Fenris159@users.noreply.github.com>  {email.utils.format_datetime(date)}\n")


# The files of a release, by the end of their names.
FILES = [
    ("windows-x64.exe", "Windows", "Put it in a folder of your choice and start it."),
    (".deb", "Debian, Ubuntu, Mint, Pop!_OS", "`sudo apt install ./FILE`"),
    (".pkg.tar.zst", "Arch, CachyOS, Manjaro", "`sudo pacman -U FILE`"),
    (".AppImage", "Any Linux", "Make it executable and start it, or open it with Gear Lever or AppImageLauncher."),
    (".flatpak", "Any Linux with Flatpak", "`flatpak install --user FILE`"),
    ("linux-x86_64.tar.gz", "Any Linux", "Unpack it and run `./install.sh`."),
    ("-aur.tar.gz", "AUR", "The `PKGBUILD` and `.SRCINFO` of `edup-shipyard-bin`."),
]


def notes(folder):
    _, short = version()
    files = sorted(p for p in pathlib.Path(folder).iterdir() if p.is_file())
    print(changelog()[0][2])
    print("\n## Download\n\n| System | File | Install |\n| --- | --- | --- |")
    for end, system, how in FILES:
        for file in files:
            if file.name.endswith(end):
                print(f"| {system} | [{file.name}]({REPO}/releases/download/v{short}/{file.name}) | {how.replace('FILE', file.name)} |")
    print(f"\n[Installation in detail]({REPO}/blob/v{short}/docs/install.md): the tray on GNOME, the keyring for the Frontier login, what the Flatpak may read, removing it again.")
    print("\n<details><summary>SHA-256</summary>\n\n```")
    for file in files:
        print(f"{hashlib.sha256(file.read_bytes()).hexdigest()}  {file.name}")
    print("```\n\n</details>")


match sys.argv[1:]:
    case ["write"]:
        METAINFO.write_text(metainfo()[1])
    case ["check", *tag] if len(tag) < 2:
        check(*tag)
    case ["version"]:
        print(version()[1])
    case ["debian"]:
        debian()
    case ["notes", folder]:
        notes(folder)
    case _:
        sys.exit(__doc__)
