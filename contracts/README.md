# Shared Engineering Guardrails report

Optional `--format guardrails` exports the versioned data contract in guardrails-report.schema.json. Existing formats/defaults and exit policies remain unchanged. No shared runtime is required.

This schema is vendored identically in the five independent repositories. Canonical source: cpp-engineering-guardrails/contracts/guardrails-report.schema.json. Change its version and review all five exports together when changing its semantics.

`analysisStatus` describes selected analysis coverage, not code quality. `scope.complete` equals whether analysisStatus is COMPLETE. Intentional exclusions can coexist with complete selected analysis; unreadable, unsupported or failed requested analysis is INCOMPLETE. Omissions include reasons distinguishing these cases. A COMPLETE scan can contain unresolved findings. Checks record actual execution; target tests not executed are UNVERIFIED. Unknown counts/revision are null. Measurements without values remain UNMEASURED. Findings default to REVIEW, never automatically FIXED.

Severity, confidence and verification are independent. Original severities and evidence provenance survive normalization. Rust info/medium/high translate to P3/P2/P1 as scale labels; blocker has null normalized severity because a build failure, measured budget regression and a safety issue are not interchangeable. A normalized P1 heuristic remains a heuristic.

Notebooks retain cell identity. No findings or absent baseline entries certify a fix. Consumers must reject unsupported schemaVersion instead of guessing.

For design/review use an available EGM installation when requested; implementation/TDD/debugging can use an available Superpowers installation. These remain optional orchestration layers and do not replace native verification or become installation dependencies.

Agent-effectiveness evaluation needs comparable fresh contexts, independent rubrics, raw outcomes and actual usage. A small pilot is not proof of productivity. Read optional evaluation assets when evaluating the skill; ordinary edits need not load them.

Schema SHA-256 for v1: `6f56627818c37fc883ae6d7fa01e7153a546e3895ea66ad993e6f4f5fcde33f8`.

Packaging note: the portable Agent Skills specification describes scalar metadata, while Hermes officially documents nested `metadata.hermes` (https://hermes-agent.nousresearch.com/docs/user-guide/features/skills/#skillmd-format). Preserve the existing C++/Rust Hermes extension rather than silently breaking that host. TypeScript's existing tag list is likewise retained as a documented metadata extension. These packages do not claim strict scalar-only frontmatter compliance. Required name/description, versions and local reference paths still need validation; different tool/skill versions are intentional where documented.


