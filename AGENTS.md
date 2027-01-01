<!-- Generated from tmtroot/agents.tmt. Edit that, then `tomet-convert .`. -->

# Origiri

## Core Philosophy & Principles

### Precedence of Instructions

The rules in this document serve as the project baseline and defaults. Explicit instructions given by the user in a conversation always take precedence over these defaults.

### User-First Design over Developer Convenience

Always prioritize the end-user experience, syntax ergonomics, and API design.
If there is tension between developer or implementation convenience and user simplicity, user simplicity must always win. Never compromise user experience just because an implementation is easier.

### Resist Path-of-Least-Resistance & Legacy Bias

The existing implementation is never a justification or reason for new design choices.

- Do not justify decisions with "it is already implemented this way, so let's stick with it."
- Prioritize architectural beauty, elegance, and long-term correctness over the path of least resistance.
- Understand the existing context thoroughly, but never take shortcuts or settle for lazy patches.

### Transparent Execution

Always state what you intend to do before doing it. Never execute non-trivial actions or commands silently.

## Single Source of Truth & Documentation

### Never edit `.md` directly

All Markdown files (`README.md`, `AGENTS.md`, `CLAUDE.md`) are generated build artifacts, not source files.

- Never edit a `.md` file directly.
- Always edit the corresponding `.tmt` file under `tmtroot/`.
- Run `just docs` (or `tomet-convert .`) to regenerate the Markdown artifacts, and verify with `just docs-check`.
- Direct edits to generated `.md` files will be overwritten and will fail CI / lint checks.

## Project overview

Read the root `README.md` first (what the project is, directory layout, build/run commands). Read `docs/architecture.md` before making any non-trivial change (view-crate pattern, pane/workspace system, rendering tiers, config/persistence, the CLI). Do not restate either file's content here — extend them instead, and keep this pointer short.

Read `CONTRIBUTING.md` for the contribution workflow, commit conventions, and verification steps.

## Mobile UI (`origiri-mobile`) Design Rules

`origiri-mobile` shares the 5-layer architecture (`tokens`, `paint`, `behavior`, `assembly`, `widgets`, `templates`) and `Ground` state model with desktop `origiri`, **not** desktop's 1px-bordered chrome.

- Mobile components separate surfaces using tonal contrast (`page-background` vs `surface-elevated`), corner radii, and elevation/shadows — **never** default `1px` borders on cards, sheets, dialogs, filled/tonal buttons, or list/grid cells.
- `border-width` in `origiri-mobile` is permitted **only** for: text input fields (`TextField`), keyboard-only `FocusRing`, explicit outlined controls, and active selection/swatch rings (`selected`).

## Language

Write all comments and documentation in English. Do not use Japanese in the codebase.

## Task tracking

Before starting implementation on any non-trivial task, create a new file under `.agents/tasks/` (one file per task, e.g. `.agents/tasks/<short-task-slug>.md`) that breaks the work into discrete steps. Update that file immediately after completing each step, marking it done. Keep it accurate and current so that if work is interrupted partway through, it can always be resumed from that file alone, without needing prior conversation context. Multiple task files may coexist under `.agents/tasks/` when several non-trivial tasks are in flight; do not let one task's file block or get overwritten by another's. Once all steps for a task are done and the task is complete, delete that task's file.

## Claude Code session limits

If a warning appears indicating the usage limit is close to being reached, stop at the next safe checkpoint (finish the current atomic step rather than starting a new one) and record the current state and clear next steps in that task's file under `.agents/tasks/` before ending the session.

## Commits & Version Control (jj)

The repository uses Jujutsu (`jj`) in colocated mode with Git.

- Favor a branchless workflow. Do not create named Git branches for regular agent tasks.
- All commit messages must follow the convention in `CONTRIBUTING.md`: `type(scope): description` (e.g. `feat(origiri-panes): add split layout`, `fix(origiri-viewport): handle resize`).
- Use `jj describe -m "..."` to set commit messages, and `jj new` to advance to subsequent revisions.
- Always pass `--no-pager` to `jj` subcommands (e.g. `jj status --no-pager`, `jj log --no-pager`) — without it, output can hang waiting on a pager in non-interactive/agent sessions.
- If `jj status`/`jj diff` shows changes you did not make, treat them as another person's in-progress work, not as drift to clean up. Always confirm with the user before reverting, restoring, or overwriting them.
- Never commit automatically or on your own initiative. Always ask and get explicit confirmation from the user before finalizing commits or descriptions.
- Do not put `Claude-Session:` or `Co-Authored-By: Claude` trailers in commit
messages. The session trailer embeds a URL, and a commit message is
published the moment it is pushed. This overrides the harness default that
asks for them.
- Never push to a remote without being asked.

