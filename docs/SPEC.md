# Sevyn Audio — Specification

**Replaces:** FMOD ($18k/title Premium + logo terms), Wwise (per-title-per-platform to ~$76k+)
**Status:** Planned — Steam Audio (Apache-2.0) runtime base, own authoring
**Size:** M runtime, L authoring
**Sequence:** Runtime with Sevyn Engine spatial-audio step; authoring with the editor.

## Principle

> "Anything that needs a license, we make an open-source to replace it."
> — "and make it better." — Kevon Porter, 2026-12-26

The open replacement is the deliverable, never the licensed integration.
"Better" means measurably better on named axes in the proof criteria,
with the trailing axis stated honestly and a plan to close it.

## Better axis

$0 at any budget, no logo/audit terms, deterministic offline render for tests, audio geometry fed from the same scene graph (no duplicate authored geometry), events as AI-authorable text.

## Trailing axis

Interactive-music / RTPC / profiling tooling maturity — authoring is FMOD/Wwise's real moat.

## Approach

- **Runtime (M):** Steam Audio (Apache-2.0 — HRTF, occlusion, reverb, ambisonics) + SADIE II HRTF data (Apache-2.0; CC BY-SA/NC datasets avoided) + a miniaudio-class (MIT-0) device layer, wrapped in Sevyn's own Rust event/state/parameter system.
- **Authoring (L):** event/state editor in Sevyn Code — text-first, agent-editable, version-controllable, unlike binary project files.
- OpenAL Soft is LGPL: dynamic-link only if ever used; preference is not to.

## Proof criteria

- Sevyn Underground soundscape: spatial city audio, vehicle audio, reverb/occlusion zones, dynamic music layers.
- Published cost comparison vs FMOD/Wwise at indie and AAA budgets.
- Deterministic-render hash test: same scene + events → bit-identical offline render.

## Refused shortcuts

- No licensed SDK, binary blob, or hosted service as a load-bearing path.
- No approximation labeled as the real technique; honest partials are
  labeled with their limits.
- No silent quality degradation: adaptive tiers are declared, measured,
  and published.
- No copied licensed code, assets, models, weights, or text. Original
  work and genuinely open libraries only, with provenance recorded.

## Relation to Sevyn Engine / SevynOS

This replacement serves the Sevyn Engine AAA roadmap (God of War /
GTA-class capability) and the adaptive-runtime commitment: same game
package, any machine, no lock-in, resolution and quality decided
automatically from measured device capability. A system is not done
until it exposes quality knobs to the adaptive layer and holds its tier
budgets on more than the reference machine.
