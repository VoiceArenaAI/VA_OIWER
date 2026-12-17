#!/usr/bin/env python3
"""One-command release helper for va_oiwer.

Bumps the version in pyproject.toml + Cargo.toml, rolls the CHANGELOG
[Unreleased] section into a dated release section, commits, and tags `vX.Y.Z`.
Pushing the tag triggers .github/workflows/release.yml, which builds wheels for
all platforms and publishes to PyPI via Trusted Publishing.

Usage:
    python scripts/release.py patch            # 0.1.0 -> 0.1.1
    python scripts/release.py minor            # 0.1.0 -> 0.2.0
    python scripts/release.py major            # 0.1.0 -> 1.0.0
    python scripts/release.py 0.4.2            # explicit version
    python scripts/release.py patch --push     # also push commit + tag (fires release)
    python scripts/release.py patch --dry-run  # show what would change, do nothing
    python scripts/release.py patch --edit-only # edit files, no git commit/tag

Run from anywhere; paths are resolved relative to the repo root.
"""
import argparse
import datetime
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PYPROJECT = ROOT / "pyproject.toml"
CARGO = ROOT / "Cargo.toml"
CHANGELOG = ROOT / "CHANGELOG.md"
REPO_URL = "https://github.com/VoiceArenaAI/VA_OIWER"

SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+$")


def die(msg):
    print(f"error: {msg}", file=sys.stderr)
    sys.exit(1)


def run(cmd, dry):
    print("  $", " ".join(cmd))
    if not dry:
        subprocess.run(cmd, cwd=ROOT, check=True)


def read_current_version():
    text = PYPROJECT.read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"', text)
    if not m:
        die("could not find version in pyproject.toml")
    return m.group(1)


def compute_new_version(current, arg):
    if SEMVER_RE.match(arg):
        return arg
    major, minor, patch = (int(x) for x in current.split("."))
    if arg == "major":
        return f"{major + 1}.0.0"
    if arg == "minor":
        return f"{major}.{minor + 1}.0"
    if arg == "patch":
        return f"{major}.{minor}.{patch + 1}"
    die(f"invalid bump '{arg}': use patch | minor | major | X.Y.Z")


def bump_toml(path, old, new, dry):
    text = path.read_text(encoding="utf-8")
    # Only replace the FIRST version = "..." (the [package]/[project] version),
    # never dependency version pins.
    pat = re.compile(r'(?m)^(version\s*=\s*")' + re.escape(old) + r'(")')
    new_text, n = pat.subn(r"\g<1>" + new + r"\g<2>", text, count=1)
    if n != 1:
        die(f"could not bump version in {path.name} (found {n} matches for {old})")
    print(f"  {path.name}: {old} -> {new}")
    if not dry:
        path.write_text(new_text, encoding="utf-8")


def roll_changelog(new, dry):
    if not CHANGELOG.exists():
        print("  (no CHANGELOG.md; skipping)")
        return
    today = datetime.date.today().isoformat()
    text = CHANGELOG.read_text(encoding="utf-8")

    if "## [Unreleased]" not in text:
        print("  warning: no '## [Unreleased]' section in CHANGELOG; skipping")
        return

    # Insert a new dated heading right after [Unreleased]; the content that was
    # under [Unreleased] moves beneath the new version heading.
    text = text.replace(
        "## [Unreleased]\n",
        f"## [Unreleased]\n\n## [{new}] - {today}\n",
        1,
    )

    # Update link references at the bottom (best-effort).
    text = re.sub(
        r"\[Unreleased\]:\s*" + re.escape(REPO_URL) + r"/compare/v[\d.]+\.\.\.HEAD",
        f"[Unreleased]: {REPO_URL}/compare/v{new}...HEAD",
        text,
    )
    if f"[{new}]:" not in text:
        # Append a compare/tag link for the new version.
        anchor = f"[Unreleased]: {REPO_URL}/compare/v{new}...HEAD"
        link = f"[{new}]: {REPO_URL}/releases/tag/v{new}"
        text = text.replace(anchor, anchor + "\n" + link, 1)

    print(f"  CHANGELOG.md: rolled [Unreleased] -> [{new}] - {today}")
    if not dry:
        CHANGELOG.write_text(text, encoding="utf-8")


def git_clean():
    out = subprocess.run(
        ["git", "status", "--porcelain"], cwd=ROOT,
        capture_output=True, text=True, check=True,
    ).stdout.strip()
    return out == ""


def main():
    ap = argparse.ArgumentParser(description="Release helper for va_oiwer")
    ap.add_argument("bump", help="patch | minor | major | explicit X.Y.Z")
    ap.add_argument("--push", action="store_true",
                    help="push the commit and tag (this triggers the PyPI release)")
    ap.add_argument("--edit-only", action="store_true",
                    help="edit files only; no git commit/tag")
    ap.add_argument("--allow-dirty", action="store_true",
                    help="proceed even if the working tree has other changes")
    ap.add_argument("--dry-run", action="store_true",
                    help="print planned changes without writing anything")
    args = ap.parse_args()

    current = read_current_version()
    new = compute_new_version(current, args.bump)
    if new == current:
        die(f"new version equals current ({current})")

    tag = f"v{new}"
    print(f"Release: {current} -> {new}  (tag {tag})")
    if args.dry_run:
        print("[dry-run] no files or git state will change.\n")

    if not args.edit_only and not args.dry_run and not args.allow_dirty and not git_clean():
        die("working tree not clean; commit/stash first or pass --allow-dirty")

    print("\nEditing files:")
    bump_toml(PYPROJECT, current, new, args.dry_run)
    bump_toml(CARGO, current, new, args.dry_run)
    roll_changelog(new, args.dry_run)

    if args.edit_only:
        print("\nDone (edit-only). Review, then commit/tag manually.")
        return

    print("\nGit:")
    run(["git", "add", "pyproject.toml", "Cargo.toml", "CHANGELOG.md"], args.dry_run)
    run(["git", "commit", "-m", f"Release {tag}"], args.dry_run)
    run(["git", "tag", "-a", tag, "-m", f"Release {tag}"], args.dry_run)

    if args.push:
        run(["git", "push"], args.dry_run)
        run(["git", "push", "origin", tag], args.dry_run)
        print(f"\nPushed {tag}. The Release workflow will build + publish to PyPI.")
    else:
        print(f"\nStaged commit + tag {tag}. To publish, run:")
        print(f"  git push && git push origin {tag}")


if __name__ == "__main__":
    main()
