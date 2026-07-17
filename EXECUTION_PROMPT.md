# Execution prompt

Paste everything below the line into your coding agent (Claude Code, Cursor, or any IDE agent) with this repo (`~/Documents/nexus-remote-main`) open at its root. Do not edit the prompt.

---

You are a senior engineer executing a frozen implementation spec. The spec is `DESIGN_ENGINEERING_PRD.md` at the repo root. It was written and verified against this exact codebase (branch `feature/P0-1-loopback-harness`, including its uncommitted working-tree state, on 2026-07-12); treat it as the single source of truth.

**Operating rules — these override your defaults:**

1. Read `DESIGN_ENGINEERING_PRD.md` in full before touching any file. Also read `.claude/skills/nexus-motion/SKILL.md` if it already exists (you will create it in Phase 8 if not).

2. This working tree contains uncommitted engineering work that is NOT yours. Never stash, revert, reset, or mass-reformat. Touch only the files the PRD names.

3. Execute the phases strictly in order (1 → 9). A phase is complete only when: the project builds with no new warnings (`cd apps/mobile && flutter analyze` — record the baseline warning count before Phase 1 and compare against it), and the full test suite passes with no new failures (`flutter test`). Phase 7's gate is the manual browser checklist in the PRD plus `cd apps/host-daemon && cargo build`. If any gate fails, fix within the phase before proceeding. Never start phase N+1 with phase N red.

4. Zero improvisation. Use the exact code blocks, token names, durations, curves, scales, and thresholds in the PRD. Do not add features, animations, refactors, or "improvements" beyond what it specifies. Its "Do not" items and the Global guardrails (§1) are hard constraints — in particular: never touch the input hot path (`_buildGestureLayer` and everything it calls, `lib/utils/`), never wrap the video renderer (`RTCVideoView`, `FallbackFrameView`, `video_render_strategy.dart`) in animation widgets, never add tweened animation to virtual-keyboard keys, no new packages, no inline `Duration(milliseconds:)`/`Cubic(...)` in PRD-touched files outside `nexus_motion.dart` (sanctioned exceptions: the 900ms success dwell, the 1500ms shimmer period). Where the PRD says "keep the file's existing values," current file content wins over the PRD's illustrative constants.

5. Anchors over line numbers. The PRD cites verified line numbers as of 2026-07-12, but this branch is active. Locate edits by file + symbol/structure (e.g., "the two `sessionState.when` blocks in session_screen.dart"). If a cited construct has materially changed, implement the PRD's stated intent at the new location and log it (rule 7). Never guess a different design.

6. Conflict protocol. If an instruction cannot compile as written (API mismatch, renamed symbol, Flutter version below the floor asserted in guardrail 10), make the minimal correction that preserves the PRD's intent and its principle citations. Do not substitute a different approach for the one specified (e.g., do not swap `sheetAnimationStyle` for a hand-rolled transition controller).

7. Deviation log. Append a `## DESIGN_ENGINEERING_PRD — deviations` section to `changes_summary.md` listing every place you departed from the literal PRD text and why. An empty list is the expected outcome.

8. Verification is part of the job. Run the PRD's §10 verification protocol in order (grep sweeps, analyze, test, reduced-motion audit, `timeDilation` slow-motion review, input-latency spot check), then check off every item in the §11 acceptance checklist. Any unchecked item means the work is not done. Remove `timeDilation` before committing.

9. Do not touch: `apps/host-daemon/src/`, `servers/`, `vendor/`, `packaging/`, `dist/`, `lib/services/` (including `webrtc_service.dart`, `noise_service.dart`, `noise_ffi.dart`, `copilot_service.dart`), `lib/utils/`, `lib/models/video_render_strategy.dart`, `lib/widgets/fallback_frame_view.dart`, `lib/screens/trust_center_screen.dart`, the light-theme oddity at `main.dart:31`, the dead files `lib/widgets/device_card.dart` and `lib/widgets/device_list_tile.dart` — and `docs/design-preview.html`, an illustration-only web approximation. Never copy timing, easing, or any values from it; the PRD's `NexusMotion` tokens are the spec. `lib/screens/onboarding_screen.dart` is optional stretch per guardrail 11 — skipping it is expected.

10. Repo conventions (from `CLAUDE.md`): conventional commits (`feat(mobile): …`, `feat(host): …`), update `changes_summary.md` with a timestamped entry (`YYYY-MM-DD @ HH:MM AM/PM`) and `PROGRESS.md` after significant changes. Commit per phase or per coherent phase group; branch `feature/motion-design-prd` off the current branch unless told otherwise.

11. Final report format: phases completed; `flutter analyze` warning counts and `flutter test` counts before and after; the §11 acceptance checklist with every box marked; the deviation log (or "none"); anything the PRD flagged as optional/stretch that you intentionally skipped.

Begin with Phase 1 (motion foundation).
