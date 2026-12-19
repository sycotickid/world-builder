# CEO review, round 2: the bet is stronger; protect it

## What changed in the bet
Round 1's thesis was "the engine is exceptional and the experience undersells it". Since then the engine pulled further ahead:
- **Credible deep time.** The continent fix (`wip/continent-fix`, 0.14.0) keeps continents compact over 1–3 Gyr (fatness 0.45–0.65 vs 0.33 on master). No competitor simulates billions of years at all; we can now do it without the world dissolving into ribbons.
- **Measured realism.** The R7 scorecard (PR #1) scores a generated world against Earth on hypsometry, landmasses, coastlines, rivers, climate and people (aggregates 0.79–0.89 on the four default seeds). "Scientifically grounded" moves from a claim to a number we can show ([26](../proposals/26-world-health-card.md)).
- **A better climate.** 0.13.1 ocean heat transport and upwelling; R12 (draft) removes desert/polar biases with physical terms.
- **A showpiece history.** The chronicle reads like a book now: natural names, prose summaries, an annals appendix.

## What's at risk
1. **Trust, in a new form.** Every engine improvement bumps `ENGINE_VERSION`, and reopening a project replays it with the new engine, unchecked. Three or four bumps are queued. The faster the science improves, the more often saved worlds change under their owners. Fix the policy before the next merge ([25](../proposals/25-engine-upgrades-and-saved-worlds.md)).
2. **Experience debt is compounding.** Zero of round 1's 13 experience proposals shipped. Each new engine feature (volcanism, detail rivers, chronicle) adds surface the first-run user never finds.
3. **Spec drift.** The SPEC promises wind/current/slope/watershed layers and stage previews the app doesn't have. Either build them ([21](../proposals/21-spec-layers-wind-slope-watersheds.md), [22](../proposals/22-phase-f-stage-previews.md)) or mark them "not yet" in the SPEC so it keeps describing the product.

## Positioning, refined
> **Terracana grows worlds you can keep.** A planet with four billion years of history, an Earth-likeness report to prove it, and peoples that are yours.

The owner's own use (replace generated civilisations with their own) is the purest version of the writer persona: the simulation supplies the *stage* (land, climate, deep history), and the user supplies the *cast*. Make that explicit in the product ([19](../proposals/19-civilisations-first-class.md)).

## Calls I'd make
- Allocate the next implementation cycle to "protect and stage": 25 stage 1, 02, 19 roster, 20, 22, 24.
- Keep the research cycle on its branches (correct as is), but require each engine-version bump to carry a one-line "what changes in reopened projects" note.
- Defer the bigger bets (touch-ups, export recipes, identity) one more cycle.
