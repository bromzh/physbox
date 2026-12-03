"""Audit publication source language, catalog parity and localized format placeholders."""
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
CYRILLIC = re.compile(r"[\u0400-\u04ff]")
LITERAL = r'"(?:\\.|[^"\\])*"'
PLACEHOLDER = re.compile(r"(?<!\{)\{([^{}]*)\}(?!\})")


def fields(text):
    """Preserve field identity and formatting, allowing translation to reorder named fields."""
    result = []
    positional = 0
    for match in PLACEHOLDER.finditer(text):
        key, separator, spec = match[1].partition(":")
        if not key:
            key = str(positional)
            positional += 1
        result.append((key, separator + spec))
    return sorted(result)


def main():
    catalog_dir = ROOT / "crates/common/locales"
    en = json.loads((catalog_dir / "en.json").read_text(encoding="utf-8"))
    ru = json.loads((catalog_dir / "ru.json").read_text(encoding="utf-8"))
    assert en.keys() == ru.keys(), "Application catalogs have different keys"
    for key, value in en.items():
        assert key == value, f"English key differs from source: {key}"
        assert fields(value) == fields(ru[key]), f"Format placeholders differ: {key}"
        assert ru[key], f"Empty Russian message: {key}"
    web_en = json.loads((ROOT / "web-locales/en.json").read_text(encoding="utf-8"))
    web_ru = json.loads((ROOT / "web-locales/ru.json").read_text(encoding="utf-8"))
    assert web_en.keys() == web_ru.keys(), "Loader catalogs have different keys"
    paths = [p for folder in ["src", "crates", "scripts", "docs", "web-locales"]
             for p in (ROOT / folder).rglob("*") if p.is_file()]
    paths += [p for p in ROOT.iterdir() if p.is_file()]
    for path in paths:
        if path.suffix not in {".rs", ".wgsl", ".py", ".ps1", ".md", ".html", ".toml", ".json", ".yml", ".tsv"}:
            continue
        text = path.read_text(encoding="utf-8-sig")
        if path not in [catalog_dir / "ru.json", ROOT / "web-locales/ru.json"]:
            assert not CYRILLIC.search(text), f"Non-English source text: {path.relative_to(ROOT)}"
        if path.suffix == ".rs":
            for match in re.finditer(r"\b(?:physbox_common::|crate::)?tr(?:_format)?!\(\s*(" + LITERAL + ")", text):
                key = json.loads(match[1])
                assert key in en, f"Uncataloged message in {path.relative_to(ROOT)}: {key}"
    print(f"Source language clean; {len(en)} application and {len(web_en)} loader messages match.")


if __name__ == "__main__":
    main()
