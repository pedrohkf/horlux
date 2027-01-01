<!-- Modificado pelo Horlux a partir da Impeccable, de Paul Bakaus (Apache 2.0). Veja AVISO.md. -->

Responda em português. Antes de começar:

1. Leia o `DESIGN.md` do projeto, se existir, e procure no cérebro (`search`) as decisões de design já tomadas. Elas valem mais do que o gosto desta peça.
2. Antes de mexer em qualquer tela, leia [a base comum](referencias/base.md).
3. Fique no assunto desta peça. O que achar fora dele, relate em vez de mudar.

---

Critique one screen or flow as a design director. Report only: do not edit files.

## Look

Resolve one concrete target. Read its source and see it rendered, with a browser tool or an image the user sent. If you could not see it rendered, say so on the first line of the report.

## Evaluate

- **Design specificity:** Is the composition, interaction, and visual language grounded in this product, or could an unrelated product use it unchanged? Judge this first.
- **Holistic design:** Hierarchy, information architecture, emotional fit, discoverability, composition, typography, color, accessibility, states, copy, and edge cases.
- **Cognitive load:** Consult the Cognitive Load Assessment in [rubrica.md](referencias/rubrica.md) and report checklist failures and decision points with more than four visible options.
- **Emotional journey:** Peak-end rule, emotional valleys, and reassurance at high-stakes moments.
- **Nielsen heuristics:** Consult the Heuristics Scoring Guide in [rubrica.md](referencias/rubrica.md) and score all ten heuristics from 0 to 4, marking any heuristic the mode-applicability rule allows as `n/a` rather than forcing a score.
- **Persona red flags:** Select personas using the table in [rubrica.md](referencias/rubrica.md), plus 1 to 2 project-specific personas from the project's real users when documented, and walk each through the primary action.

## Report

Start with the design specificity verdict: does this feel authored for this product, or could an unrelated product use it unchanged? Then the health score:

| # | Heuristic | Score | Key Issue |
|---|-----------|-------|-----------|
| 1 | Visibility of System Status | ? | [specific finding and next point, or "n/a" if solid] |
| 2 | Match System / Real World | ? | |
| 3 | User Control and Freedom | ? | |
| 4 | Consistency and Standards | ? | |
| 5 | Error Prevention | ? | |
| 6 | Recognition Rather Than Recall | ? | |
| 7 | Flexibility and Efficiency | ? | |
| 8 | Aesthetic and Minimalist Design | ? | |
| 9 | Error Recovery | ? | |
| 10 | Help and Documentation | ? | |
| **Total** | | **??/[applicable max]** | **[Rating band]** |

The applicable maximum is 4 times the number of scored heuristics. Score honestly: a 4 means genuinely excellent, and most real interfaces land between 20 and 32 out of 40.

Then, in this order:

1. **What works:** 2 to 3 specific strengths and why.
2. **Priority issues:** the 3 to 5 with the highest impact, each with severity, exact location, why it hurts the user and a concrete fix.
3. **Persona red flags:** the exact elements that fail each persona.
4. **Other findings:** one line each.
5. **Next step:** ask the user which issues to fix.

Name exact elements, never write "consider exploring", and do not soften the criticism.

### Scoring the report

| Score Range (of 40) | Percentage | Rating | What It Means |
|---|---|---|---|
| 36–40 | 90%+ | Excellent | Minor polish only; ship it |
| 28–35 | 70%+ | Good | Address weak areas, solid foundation |
| 20–27 | 50%+ | Acceptable | Significant improvements needed before users are happy |
| 12–19 | 30%+ | Poor | Major UX overhaul required; core experience broken |
| 0–11 | <30% | Critical | Redesign needed; unusable in current state |

When heuristics were scored `n/a`, read the band from the percentage (for example 24/32 is 75%, which is Good).

#### Issue Severity (P0–P3)

- **P0 (Blocking):** Prevents task completion entirely; fix immediately.
- **P1 (Major):** Causes significant difficulty or confusion; fix before release.
- **P2 (Minor):** Annoyance with a workaround; fix in the next pass.
- **P3 (Polish):** Nice to fix with no real user impact; fix if time permits.

Rule of thumb: if a user would contact support about it, it is at least P1.
