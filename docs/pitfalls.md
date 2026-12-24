# Pitfalls

Mistakes already made in this repository, each with the rule that prevents it. Keep each one to the mistake and the rule. Add one in the same change whenever a mistake is worth not repeating. For a project that uses the skill, the equivalent is its `rust/RULES.md` (`rust-guardrails rules`).

## Evidence and gates

**A check that could not run looked like a pass.** Without the AST engine, the syntactic gate checks found nothing and would have passed. A check that did not run is `FAIL` (or `skip` when the user asked), never `pass`; an analyzer that fails still fails a configured gate.

**Writing a baseline erased the gate result of the same run.** Read every comparison input before writing any snapshot, and write a baseline only after the run passed.

**Test fixtures counted as the auditor's own tests.** The first gate baseline counted `#[test]` items inside `tests/fixtures/`. Fixtures are inputs, not tests; keep them out through `.rust-rails.toml`.

**A flag-dependent scope made the baseline flip.** Running `gate` once with and once without `--exclude` rewrote the baseline each time. Put scope that must always hold in `.rust-rails.toml`, not in a flag someone has to remember.

**The gate failed on code the agent may not edit.** It flagged rust-anything's generated `pyconv.rs`. Before adding a gate check, run it on generated and vendored code too. Skip only files a manifest identifies as generated, and keep a counterexample with another manifest.

**Agents skipped the bundled gate because it was not on PATH.** `SKILL.md` said "when `rust-guardrails` is available", and three of three test agents looked on PATH, found nothing and reported it as not applicable. Give the exact command for a tool the skill ships, and test the instructions with an agent that has only the skill.

**The skill installed inside a project was gated as project code.** Its own auditor and examples counted as 36 of 37 production files and failed `unsafe-docs`. Test the gate in a project that contains a project-level install.

**`CARGO_TERM_QUIET=true`, which `SKILL.md` itself suggests, blinded the gate.** Failing tests came out as "build or test harness failed", without names. Set every variable that changes the output you parse when you start the child process.

## Precision

**A `SAFETY:` inside a string counted as a comment.** Protect literal spans (raw strings and literals in macros included) before looking for comments.

**Test-only filtering hid production code.** A source reachable from production stays in scope even when tests also use it. A test helper named `lib.rs` is not a crate root by its basename.

**Documentation findings failed `--fail-on high`.** A missing `SAFETY:` or `# Safety` is medium review evidence. A real hazard such as a production `static mut` must still fail the gate; keep both cases as regressions.

**Splitting a `cfg(...)` at commas misread `,test,` inside a quoted value.** Parse cfg predicates as syn metadata instead of splitting text.

**The extension-module test classifier turned real failures into skips.** It took any host-looking token as the missing symbol (the referencing `PyInit_` function, macOS "referenced from" lines, translated MSVC messages) and skipped when any, not every, unresolved symbol was a host symbol. A failure becomes a skip only when every unresolved symbol, read from the symbol position, is a host symbol; keep mixed compile-plus-link and translated-linker counterexamples.

**A workspace root counted as memberless when it had no `members` key,** and a `[workspace] # comment` header was not read as the table, so an extension-crate root was skipped with its members' tests unrun. Cargo makes path dependencies members implicitly. When a skip depends on reading a manifest, model the Cargo rules that add work (implicit members), strip comments from table headers, and lean misses toward FAIL.

**rust-anything's enabled marker was matched file-wide,** so every function sharing a file with an enabled unit counted as enabled. Tie another tool's markers to the unit they name, and inside that unit's block to the names it swaps: a partial enable swaps only some exports.

**A test looked for a check by its id anywhere in the output,** and a note line mentioning the id (or a temp path containing it) satisfied or broke it. Match the check line itself (`<status>  <id>`).

**Reading another tool's state without its own rules made every enabled port look stale.** fast-anything's staleness check ignores its own blocks inside an enabled function, so a plain text search flagged them all. Mirror the tool's normalization and name the source function it mirrors.

**`error-tests` saw only `Err(..)`, so a crate whose errors came from `ok_or_else` reported 0 error paths.** Teaching a baselined check to see more would then have failed every project with a committed baseline. Give the new hits their own signal and record the detection version: accept only what the old version could not see, once, even while `HEAD` still holds the old baseline.

**`git diff --name-only` hid renamed source paths from `write-scope`.** Renaming an out-of-scope file into `--write-scope` reported only the destination path and passed. Pass `--no-renames` to `git diff --name-only` so both the removed source and the added destination are checked, and keep a rename regression test.

## Editing and history

**A `perl -pi` diagnostic `print` ended up inside a source file,** and `git checkout` could not restore a file that was never committed. Edit with exact replacements; back up untracked files before an experiment, and check `git diff` after any scripted edit.

**Pre-existing uncommitted work and a new feature shared files.** Separate them before committing: rebuild the earlier version of each shared file in the index (`git hash-object -w` plus `git update-index --cacheinfo`), and check each version against the diff stat recorded before the new work.

**An example failed `cargo fmt --check` after being written in the auditor's style.** The tool's `rustfmt.toml` allows much longer lines than the examples' defaults. Run `cargo fmt --check` per manifest, and scope formatting to the files of the change.

**A CI step held two commands.** On Windows, pwsh reports only the last command's exit code, so an earlier failure would pass unnoticed. Give each command its own step (caught in review before it shipped).

**`run-guardrails.ps1` did not parse in Windows PowerShell 5.1.** It used `1>&2`, a reserved operator, and CI ran the scripts only with PowerShell 7. Check shipped `.ps1` files with the version Windows includes, and run the installed wrapper once after an update.

**CI stayed red for days, and each failure hid the next.** The Windows installer step used a project folder nobody created, so the steps after it never ran and `clean-cache.ps1` shipped without an exit code. Then a local worktree committed as a submodule broke `checkout` in every job. Read the CI result after each push, and when a step has been failing, run the later ones too.

## Heuristic checks

**The first `recorded-literals` check flagged 90 legitimate strings in this auditor.** It compared every production literal with every string inside a test assertion, so CLI flags, labels and name tables matched. Run a new heuristic check on this repository and on rust-anything's demo fixtures before it ships. Narrow it to the shape of the shortcut it targets (here: values the code returns, and direct arguments of `assert_eq!`), and keep the near miss as a test.

**Editing Rust strings with backslashes through perl broke them three times** (`replace('\\', "/")` became `replace('\', "/")`). Edit Rust that contains backslashes with exact replacements, not shell one-liners, and build right after any scripted edit.
