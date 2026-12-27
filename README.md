# Sevyn Audio

Open spatial audio + authoring replacing FMOD/Wwise — $0 at any budget, deterministic, AI-authorable. Part of SevynOS / Sevyn Engine.

> "Anything that needs a license, we make an open-source to replace it."
> — "and make it better."
> — Kevon Porter, 2026-12-26

> "With this approach, we can have SevynOS as a beacon of hope in the gaming
> space, open, play our games on any machine, no lock-in."
> — Kevon Porter, 2026-12-26

**Replaces:** FMOD ($18k/title Premium + logo terms), Wwise (per-title-per-platform to ~$76k+)
**Status:** Building — deterministic spatial mixer core implemented; Steam Audio/authoring still planned

## Better, measurably

$0 at any budget, no logo/audit terms, deterministic offline render for tests, audio geometry fed from the same scene graph (no duplicate authored geometry), events as AI-authorable text.

**Trails today:** Interactive-music / RTPC / profiling tooling maturity — authoring is FMOD/Wwise's real moat.

## Approach

- **Runtime (M):** Steam Audio (Apache-2.0 — HRTF, occlusion, reverb, ambisonics) + SADIE II HRTF data (Apache-2.0; CC BY-SA/NC datasets avoided) + a miniaudio-class (MIT-0) device layer, wrapped in Sevyn's own Rust event/state/parameter system.
- **Authoring (L):** event/state editor in Sevyn Code — text-first, agent-editable, version-controllable, unlike binary project files.
- OpenAL Soft is LGPL: dynamic-link only if ever used; preference is not to.

## Implemented increment (2026-12-26)

Deterministic spatial mixer in `src/lib.rs`: inverse distance
attenuation, HRTF-style spatialization (equal-power pan + Woodworth
spherical-head ITD fractional delay + head-shadow lowpass), occlusion
(gain + lowpass from an engine-supplied factor — same scene graph, no
duplicate authored geometry), Schroeder reverb bus with per-voice sends,
buses, RTPC-style parameters with curves + smoothing, and text-defined
events (AI-authorable, diffable — `parse_events`).

Proof property FMOD/Wwise don't give you: bit-deterministic offline
render, hash-verified in tests, so audio regressions are CI failures.
Honest limits: analytic spherical-head model, **not** a measured HRTF
dataset and not Steam Audio; no device output layer yet, no authoring
editor, no ambisonics. Authoring maturity remains the trailing axis.

## Proof criteria

- Sevyn Underground soundscape: spatial city audio, vehicle audio, reverb/occlusion zones, dynamic music layers.
- Published cost comparison vs FMOD/Wwise at indie and AAA budgets.
- Deterministic-render hash test: same scene + events → bit-identical offline render.

## Program rules

1. The open replacement is the deliverable. Licensed integration is not
   planned; any exception requires Kevon's explicit word.
2. "Better" is measurable, not a slogan — it appears above with numbers,
   and the trailing axis is stated just as plainly.
3. Adopting a genuinely open library (MIT/Apache/BSD/zlib/CC0) satisfies
   the principle. Source-available-but-restricted does not.
4. No binary blobs, no patent-pool codecs as load-bearing paths, no
   hosted-service dependencies that can be revoked, no kernel anti-cheat.
5. Built properly: no shims, no approximation labeled as the real
   technique. Quality tiers for performance are proper engineering;
   faking a system is not.
6. Adaptive by default: quality knobs + tier budgets + frame-cost
   reporting for the engine's adaptive runtime, so games run playable
   and honest on any machine.

Full spec: [docs/SPEC.md](docs/SPEC.md). Contributing:
[CONTRIBUTING.md](CONTRIBUTING.md) (DCO sign-off, no CLA).

Part of [SevynOS](https://github.com/realkevonporter/sevynos) /
[Sevyn Engine](https://github.com/realkevonporter/sevyn-game-engine).
Sister replacement repos live under
[github.com/realkevonporter](https://github.com/realkevonporter) with the
`sevyn-` prefix.

## Round 2 (2026-12-27): HRTF data path, geometric occlusion, reverb authoring

`src/authoring.rs` — HRTF grid with bilinear azimuth/elevation interpolation
(per-band ILD, ITD, pinna notch; max ITD 656 us at 90 degrees) loadable from
measured CSV; the bundled grid is synthetic spherical-head data and labelled
as such in its provenance field, never passed off as measured. Geometric soft
occlusion against AABB occluders (5-ray, per-band transmission: full wall
occlusion amount 0.675, edge/partial 0.540, clear path exactly 1.0). Reverb
authoring from room data: Sabine/Eyring RT60 per band (20x8x15 m hall, 1 kHz:
Sabine 1.33 s), image-source early reflections, suggested wet gain, and a
text authoring format for rooms/occluders. 13 tests.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE). Adopted open libraries keep
their own licenses, recorded where they are adopted.
