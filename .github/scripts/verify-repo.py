#!/usr/bin/env python3
"""Verify Rust Engineering Guardrails schema, Markdown links, and versions.

Uses Python standard library only (and additionally runs `jsonschema` if installed).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any, Optional

REPO = Path(__file__).resolve().parents[2]
CANONICAL_SCHEMA_LF_SHA256 = (
    "b496bfa55ad5414d8dcd0446c134afaad176d60919d54557bf50452e9d0b11e1"
)
IGNORED_SCHEMA_KEYS = {"$schema", "$id", "title", "definitions"}
SUPPORTED_SCHEMA_KEYS = {
    "type",
    "additionalProperties",
    "required",
    "properties",
    "const",
    "enum",
    "items",
    "minItems",
    "contains",
    "$ref",
    "minLength",
    "minimum",
    "anyOf",
    "allOf",
    "if",
    "then",
}


def json_equal(a: Any, b: Any) -> bool:
    if type(a) is bool or type(b) is bool:
        return type(a) is type(b) and a is b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return a == b
    if type(a) is not type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(json_equal(x, y) for x, y in zip(a, b))
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(
            json_equal(a[k], b[k]) for k in a
        )
    return a == b


def matches_type(value: Any, expected: str) -> bool:
    if expected == "object":
        return isinstance(value, dict)
    if expected == "array":
        return isinstance(value, list)
    if expected == "string":
        return isinstance(value, str)
    if expected == "boolean":
        return isinstance(value, bool)
    if expected == "null":
        return value is None
    if expected == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if expected == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    raise ValueError(f"unsupported schema type: {expected}")


def resolve_ref(root_schema: dict[str, Any], ref: str) -> dict[str, Any]:
    if not ref.startswith("#/"):
        raise ValueError(f"unsupported $ref: {ref}")
    cur: Any = root_schema
    for part in ref[2:].split("/"):
        cur = cur[part]
    return cur


def validate_draft7(
    value: Any,
    schema: dict[str, Any],
    root_schema: dict[str, Any],
    path: str = "$",
) -> list[str]:
    unknown = set(schema.keys()) - SUPPORTED_SCHEMA_KEYS - IGNORED_SCHEMA_KEYS
    if unknown:
        raise ValueError(
            f"unsupported schema keyword(s) at {path}: {sorted(unknown)}"
        )

    errors: list[str] = []

    if "$ref" in schema:
        errors.extend(
            validate_draft7(
                value, resolve_ref(root_schema, schema["$ref"]), root_schema, path
            )
        )

    if "const" in schema and not json_equal(value, schema["const"]):
        errors.append(f"{path}: expected const {schema['const']!r}, got {value!r}")

    if "enum" in schema and not any(json_equal(value, opt) for opt in schema["enum"]):
        errors.append(f"{path}: value {value!r} not in enum {schema['enum']!r}")

    if "type" in schema:
        allowed = (
            schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
        )
        if not any(matches_type(value, t) for t in allowed):
            errors.append(f"{path}: expected type {allowed}, got {type(value).__name__}")
            return errors

    if isinstance(value, str) and "minLength" in schema:
        if len(value) < schema["minLength"]:
            errors.append(f"{path}: string shorter than minLength {schema['minLength']}")

    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if "minimum" in schema and value < schema["minimum"]:
            errors.append(f"{path}: value {value} < minimum {schema['minimum']}")

    if isinstance(value, dict):
        props = schema.get("properties", {})
        for req in schema.get("required", []):
            if req not in value:
                errors.append(f"{path}: missing required property {req!r}")
        if schema.get("additionalProperties") is False:
            extra = set(value.keys()) - set(props.keys())
            for k in sorted(extra):
                errors.append(f"{path}: unexpected additional property {k!r}")
        for k, subschema in props.items():
            if k in value:
                errors.extend(
                    validate_draft7(value[k], subschema, root_schema, f"{path}.{k}")
                )

    if isinstance(value, list):
        if "minItems" in schema and len(value) < schema["minItems"]:
            errors.append(f"{path}: array length {len(value)} < minItems {schema['minItems']}")
        if "items" in schema:
            for idx, item in enumerate(value):
                errors.extend(
                    validate_draft7(item, schema["items"], root_schema, f"{path}[{idx}]")
                )
        if "contains" in schema:
            if not any(
                not validate_draft7(item, schema["contains"], root_schema, f"{path}[{idx}]")
                for idx, item in enumerate(value)
            ):
                errors.append(f"{path}: no element satisfies `contains` schema")

    if "anyOf" in schema:
        if not any(
            not validate_draft7(value, branch, root_schema, path)
            for branch in schema["anyOf"]
        ):
            errors.append(f"{path}: value does not satisfy any `anyOf` branch")

    if "allOf" in schema:
        for branch in schema["allOf"]:
            errors.extend(validate_draft7(value, branch, root_schema, path))

    if "if" in schema and "then" in schema:
        if not validate_draft7(value, schema["if"], root_schema, path):
            errors.extend(validate_draft7(value, schema["then"], root_schema, path))

    return errors


def check_schema(json_paths: list[str]) -> list[str]:
    errors: list[str] = []
    schema_path = REPO / "contracts" / "guardrails-report.schema.json"
    raw = schema_path.read_bytes().replace(b"\r\n", b"\n")
    digest = hashlib.sha256(raw).hexdigest()
    if digest != CANONICAL_SCHEMA_LF_SHA256:
        errors.append(
            f"schema SHA-256 mismatch: expected {CANONICAL_SCHEMA_LF_SHA256}, got {digest}"
        )
        return errors

    schema = json.loads(raw.decode("utf-8"))
    try:
        import jsonschema  # type: ignore[import-not-found]
    except ImportError:
        jsonschema = None

    for raw_path in json_paths:
        p = Path(raw_path)
        if not p.is_file():
            errors.append(f"missing --validate-json file: {p}")
            continue
        doc = json.loads(p.read_text(encoding="utf-8"))
        errs = validate_draft7(doc, schema, schema)
        for e in errs:
            errors.append(f"{p}: {e}")
        if jsonschema is not None:
            for e in jsonschema.Draft7Validator(schema).iter_errors(doc):
                errors.append(f"{p} (jsonschema): {e.message}")
    return errors


def gh_slug(text: str) -> str:
    text = re.sub(r"`([^`]*)`", r"\1", text)
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    text = text.strip().lower()
    text = re.sub(r"[^\w\s\-]", "", text, flags=re.UNICODE)
    return re.sub(r" ", "-", text)


def headings_of(md_path: Path) -> set[str]:
    slugs: set[str] = set()
    counts: dict[str, int] = {}
    in_code = False
    for line in md_path.read_text(encoding="utf-8").splitlines():
        if line.strip().startswith("```"):
            in_code = not in_code
            continue
        if in_code:
            continue
        m = re.match(r"^#{1,6}\s+(.*)$", line)
        if m:
            base = gh_slug(m.group(1))
            counts[base] = counts.get(base, -1) + 1
            slugs.add(base if counts[base] == 0 else f"{base}-{counts[base]}")
    return slugs


def _non_code_lines(md_path: Path) -> list[str]:
    in_code = False
    lines: list[str] = []
    for line in md_path.read_text(encoding="utf-8").splitlines():
        if line.strip().startswith("```"):
            in_code = not in_code
            continue
        if not in_code:
            lines.append(line)
    return lines


def check_markdown_links() -> tuple[int, list[str]]:
    errors: list[str] = []
    checked = 0
    link_re = re.compile(r"(?<!!)\[[^\]]*\]\(([^)\s]+)\)")
    skip_parts = {
        ".git",
        "target",
        "build",
        "fixtures",
        "superpowers",
        ".superpowers",
        "evaluations",
        "node_modules",
    }
    for md in sorted(REPO.rglob("*.md")):
        if any(part in skip_parts for part in md.parts):
            continue
        lines = _non_code_lines(md)
        for m in link_re.finditer("\n".join(lines)):
            raw = m.group(1)
            if raw.startswith(("http://", "https://", "mailto:")):
                continue
            checked += 1
            path_part, anchor = raw.split("#", 1) if "#" in raw else (raw, None)
            target = md if path_part == "" else (md.parent / path_part).resolve()
            if not target.exists():
                errors.append(f"MISSING PATH: {md.relative_to(REPO)} -> {raw}")
            elif anchor is not None and target.is_file():
                if anchor not in headings_of(target):
                    errors.append(f"MISSING ANCHOR: {md.relative_to(REPO)} -> {raw}")
    return checked, errors


def extract(pattern: str, path: Path, label: str) -> str:
    m = re.search(pattern, path.read_text(encoding="utf-8"), re.MULTILINE)
    if not m:
        raise ValueError(f"could not find {label} in {path.relative_to(REPO)}")
    return m.group(1)


# The Agent Skills fields; claude.ai uploads and the Skills API reject any other key.
SPEC_FRONTMATTER = {"name", "description", "license", "compatibility", "metadata", "allowed-tools"}
SKILL_VERSION_RE = r'^  version:\s*"?([0-9]+\.[0-9]+\.[0-9]+)"?'


def _is_quoted_scalar(val: str) -> bool:
    return len(val) >= 2 and (
        (val[0] == '"' and val[-1] == '"') or (val[0] == "'" and val[-1] == "'")
    )


def _strip_yaml_quotes(val: str) -> str:
    if _is_quoted_scalar(val):
        return val[1:-1]
    return val


def _parse_frontmatter_raw(md_path: Path) -> tuple[dict[str, Any], set[str]]:
    text = md_path.read_text(encoding="utf-8")
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        raise ValueError("no YAML frontmatter at the first line")
    end_idx: Optional[int] = None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            end_idx = i
            break
    if end_idx is None:
        raise ValueError("missing closing YAML frontmatter delimiter '---'")

    data: dict[str, Any] = {}
    meta: dict[str, str] = {}
    unquoted_single_line: set[str] = set()
    in_metadata = False
    meta_indent: Optional[int] = None
    i = 1
    while i < end_idx:
        raw = lines[i]
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            i += 1
            continue
        indent = len(raw) - len(raw.lstrip(" \t"))
        if in_metadata and indent > 0:
            if meta_indent is None:
                meta_indent = indent
            if indent == meta_indent and not stripped.startswith("- ") and ":" in stripped:
                k, v = stripped.split(":", 1)
                meta[k.strip()] = _strip_yaml_quotes(v.strip())
            i += 1
            continue
        in_metadata = False
        if indent > 0 or ":" not in raw:
            i += 1
            continue
        key, val = raw.split(":", 1)
        key = key.strip()
        val = val.strip()
        if key == "metadata" and val == "":
            in_metadata = True
            meta_indent = None
            data["metadata"] = meta
            i += 1
            continue
        if val in {">-", ">", "|", "|-"}:
            parts: list[str] = []
            i += 1
            while i < end_idx and (lines[i].startswith((" ", "\t")) or lines[i].strip() == ""):
                if lines[i].strip():
                    parts.append(lines[i].strip())
                i += 1
            sep = " " if val.startswith(">") else "\n"
            data[key] = sep.join(parts)
            continue
        if _is_quoted_scalar(val):
            data[key] = _strip_yaml_quotes(val)
        else:
            data[key] = val
            unquoted_single_line.add(key)
        i += 1
    return data, unquoted_single_line


def parse_frontmatter(md_path: Path) -> dict[str, Any]:
    data, _ = _parse_frontmatter_raw(md_path)
    return data


def validate_skill_frontmatter(
    md_path: Path, expected_name: str, rel_label: str
) -> tuple[Optional[dict[str, Any]], list[str]]:
    try:
        fm, unquoted_single_line = _parse_frontmatter_raw(md_path)
    except ValueError as exc:
        return None, [f"{rel_label}: {exc}"]

    errors = [
        f"{rel_label}: frontmatter field {key!r} is outside the Agent Skills standard"
        for key in sorted(set(fm) - SPEC_FRONTMATTER)
    ]
    if fm.get("name") != expected_name:
        errors.append(
            f"{rel_label}: name must match the installed folder ({expected_name!r}), got {fm.get('name')!r}"
        )
    description = fm.get("description")
    if not isinstance(description, str) or not description.strip():
        errors.append(f"{rel_label}: missing or empty description")
    elif not 1 <= len(description) <= 1024:
        errors.append(
            f"{rel_label}: description has {len(description)} characters (1 to 1024)"
        )
    if (
        isinstance(description, str)
        and "description" in unquoted_single_line
        and (": " in description or " #" in description)
    ):
        errors.append(
            f"{rel_label}: description needs quotes: `: ` or ` #` changes how YAML reads it"
        )
    if fm.get("license") != "MIT":
        errors.append(
            f"{rel_label}: expected license 'MIT', got {fm.get('license')!r}"
        )
    meta = fm.get("metadata") if isinstance(fm.get("metadata"), dict) else {}
    if meta.get("family") != "engineering-guardrails":
        errors.append(
            f"{rel_label}: metadata.family {meta.get('family')!r} != 'engineering-guardrails'"
        )
    return fm, errors


def check_frontmatter(path: Path = REPO / "SKILL.md") -> list[str]:
    try:
        rel_label = str(path.relative_to(REPO))
    except ValueError:
        rel_label = path.name
    _, errors = validate_skill_frontmatter(
        path, "rust-engineering-guardrails", rel_label
    )
    return errors


def check_versions() -> list[str]:
    errors: list[str] = []
    skill_ver = extract(SKILL_VERSION_RE, REPO / "SKILL.md", "SKILL.md version")
    readme_skill = extract(r"skill-v([0-9]+\.[0-9]+\.[0-9]+)", REPO / "README.md", "README skill badge")
    readme_tool = extract(r"auditor-v([0-9]+\.[0-9]+\.[0-9]+)", REPO / "README.md", "README auditor badge")
    readme_msrv = extract(r"MSRV-([0-9]+\.[0-9]+)", REPO / "README.md", "README MSRV badge")
    cargo_ver = extract(r'^version\s*=\s*"([^"]+)"', REPO / "tools/rust-guardrails/Cargo.toml", "Cargo.toml version")
    cargo_msrv = extract(r'^rust-version\s*=\s*"([^"]+)"', REPO / "tools/rust-guardrails/Cargo.toml", "Cargo.toml rust-version")
    report_skill = extract(r'\("skillVersion",\s*"([^"]+)"\.into\(\)\)', REPO / "tools/rust-guardrails/src/report.rs", "report.rs skillVersion")

    if len({skill_ver, readme_skill, report_skill}) != 1:
        errors.append(
            f"skill version mismatch: SKILL.md={skill_ver}, README={readme_skill}, report.rs={report_skill}"
        )
    if cargo_ver != readme_tool:
        errors.append(f"auditor version mismatch: Cargo.toml={cargo_ver}, README={readme_tool}")
    if cargo_msrv != readme_msrv:
        errors.append(f"MSRV mismatch: Cargo.toml={cargo_msrv}, README={readme_msrv}")
    return errors


def check_companion_skills() -> tuple[int, list[str]]:
    errors: list[str] = []
    skills_dir = REPO / "skills"
    if not skills_dir.is_dir():
        return 0, ["missing skills/ directory"]

    skill_ver = extract(SKILL_VERSION_RE, REPO / "SKILL.md", "SKILL.md version")
    discovered: list[str] = []
    link_re = re.compile(r"(?<!!)\[[^\]]*\]\(([^)\s]+)\)")
    name_re = re.compile(r"^[a-z0-9-]+$")

    for entry in sorted(skills_dir.iterdir()):
        if not entry.is_dir():
            continue
        skill_md = entry / "SKILL.md"
        if not skill_md.is_file():
            errors.append(f"skills/{entry.name}: missing SKILL.md")
            continue
        skill_dir_resolved = entry.resolve()
        discovered.append(entry.name)
        if not name_re.match(entry.name):
            errors.append(f"skills/{entry.name}: folder name must match ^[a-z0-9-]+$")
        rel_label = f"skills/{entry.name}/SKILL.md"
        fm, fm_errors = validate_skill_frontmatter(skill_md, entry.name, rel_label)
        errors.extend(fm_errors)
        if fm is not None:
            meta = fm.get("metadata") if isinstance(fm.get("metadata"), dict) else {}
            if meta.get("version") != skill_ver:
                errors.append(
                    f"{rel_label}: metadata.version {meta.get('version')!r} != root {skill_ver!r}"
                )

        for md in sorted(entry.rglob("*.md")):
            lines = _non_code_lines(md)
            for m in link_re.finditer("\n".join(lines)):
                raw = m.group(1)
                if raw.startswith(("http://", "https://", "mailto:", "#")):
                    continue
                path_part = raw.split("#", 1)[0]
                target = (md.parent / path_part).resolve()
                try:
                    target.relative_to(skill_dir_resolved)
                except ValueError:
                    errors.append(
                        f"NON-PORTABLE LINK: {md.relative_to(REPO)} -> {raw} (escapes skills/{entry.name}/)"
                    )

    if not discovered:
        errors.append("skills/: no companion skills found")

    discovered_set = set(discovered)
    sh_text = (REPO / "install.sh").read_text(encoding="utf-8")
    sh_match = re.search(r'^COMPANION_SKILLS="([^"]*)"', sh_text, re.MULTILINE)
    if not sh_match:
        errors.append("install.sh: missing COMPANION_SKILLS declaration")
    else:
        sh_set = set(sh_match.group(1).split())
        if sh_set != discovered_set:
            errors.append(
                f"install.sh COMPANION_SKILLS mismatch: only_in_sh={sorted(sh_set - discovered_set)}, only_in_skills={sorted(discovered_set - sh_set)}"
            )

    ps_text = (REPO / "install.ps1").read_text(encoding="utf-8")
    ps_match = re.search(r"\$CompanionSkills\s*=\s*@\(([^)]*)\)", ps_text, re.DOTALL)
    if not ps_match:
        errors.append("install.ps1: missing $CompanionSkills declaration")
    else:
        ps_set = set(re.findall(r"['\"]([^'\"]+)['\"]", ps_match.group(1)))
        if ps_set != discovered_set:
            errors.append(
                f"install.ps1 $CompanionSkills mismatch: only_in_ps1={sorted(ps_set - discovered_set)}, only_in_skills={sorted(discovered_set - ps_set)}"
            )

    return len(discovered), errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--validate-json",
        action="append",
        default=[],
        help="Validate an emitted --format guardrails JSON file against contracts/guardrails-report.schema.json",
    )
    args = parser.parse_args()

    all_errors: list[str] = []
    all_errors.extend(check_schema(args.validate_json))
    link_count, link_errors = check_markdown_links()
    all_errors.extend(link_errors)
    all_errors.extend(check_versions())
    all_errors.extend(check_frontmatter())
    companion_count, companion_errors = check_companion_skills()
    all_errors.extend(companion_errors)

    if all_errors:
        for e in all_errors:
            print(f"ERROR: {e}", file=sys.stderr)
        return 1

    print(
        f"OK: schema SHA-256 verified, {len(args.validate_json)} JSON report(s) valid, "
        f"{link_count} Markdown links verified, {companion_count} companion skill(s) verified, "
        f"versions and frontmatter consistent."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
