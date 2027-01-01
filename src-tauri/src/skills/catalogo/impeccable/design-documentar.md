<!-- Modificado pelo Horlux a partir da Impeccable, de Paul Bakaus (Apache 2.0). Veja AVISO.md. -->

Responda em português. Antes de começar:

1. Leia o `DESIGN.md` do projeto, se existir, e procure no cérebro (`search`) as decisões de design já tomadas. Elas valem mais do que o gosto desta peça.
2. Antes de mexer em qualquer tela, leia [a base comum](referencias/base.md).
3. Fique no assunto desta peça. O que achar fora dele, relate em vez de mudar.

---

Generate a root `DESIGN.md` capturing the current visual design system so agents stay on-brand.

DESIGN.md follows the [official DESIGN.md format spec](https://raw.githubusercontent.com/google-labs-code/design.md/main/docs/spec.md): optional YAML frontmatter carrying machine-readable tokens, followed by up to eight markdown sections in canonical order: `## Overview`, `## Colors`, `## Typography`, `## Layout`, `## Elevation & Depth`, `## Shapes`, `## Components`, and `## Do's and Don'ts`. **Tokens in frontmatter are normative; prose explains how and where to apply them.** Omit irrelevant sections rather than inventing rules, keep exact header names for tooling, and preserve unknown sections while putting new guidance in canonical sections.

## The frontmatter: token schema

Keep the YAML frontmatter tight so every entry matches a token the project actually uses:

```yaml
---
name: <project title>
description: <one-line tagline>
colors:
  primary: "#b8422e"
  neutral-bg: "#faf7f2"
typography:
  display:
    fontFamily: "Cormorant Garamond, Georgia, serif"
    fontSize: "4.5rem"
    fontWeight: 300
    lineHeight: 1
    letterSpacing: "0em"
rounded:
  sm: "4px"
  md: "8px"
spacing:
  sm: "8px"
  md: "16px"
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.neutral-bg}"
    rounded: "{rounded.sm}"
    padding: "16px 48px"
  button-primary-hover:
    backgroundColor: "{colors.primary-deep}"
---
```

Frontmatter rules:
- **Allowed top-level token groups:** Only `colors`, `typography`, `rounded`, `spacing`, and `components` (no top-level `motion:`, `breakpoints:`, or `shadows:`; describe those in prose).
- **Token references:** Components may reference primitives with `{path.to.token}` (such as `{colors.primary}` or `{rounded.md}`); primitives may not reference each other.
- **Colors:** Use descriptive slugs (`oxblood-deep`, not `blue-800`). Hex is portable, but keep an incumbent `rgb()`, `hsl()`, `oklch()`, or wide-gamut value when it is the project's canonical source, and never contradict frontmatter values in prose.
- **Typography:** Include only real props per role (`fontFamily`, `fontSize`, `fontWeight`, `lineHeight`, `letterSpacing`, `fontFeature`, `fontVariation`).
- **Component sub-tokens:** Limited to 8 props (`backgroundColor`, `textColor`, `typography`, `rounded`, `padding`, `size`, `height`, `width`), with sibling variant keys (`button-primary`, `button-primary-hover`). Carry shadows, motion, focus rings, and `backdrop-filter` in prose instead.
- **Open scale keys:** Keep the project's existing scale names instead of renaming to Material defaults, and omit empty groups.

## When to run

Run when the project has a visual system nobody wrote down, when `DESIGN.md` has drifted, or before a major redesign.

If `DESIGN.md` already exists, **do not silently overwrite it**. Show the user the existing file first. Ask the user and stop until they answer. Offer refresh, overwrite, or merge.

Extract from the existing code. If the project has no tokens, components or rendered screens yet, say so and agree on a direction with the user before writing anything; never invent tokens.

## Scan mode

### Step 1: Find the design assets

Search in priority order: (1) CSS custom properties (`--color-`, `--font-`, `--spacing-`, `--radius-`, `--shadow-`, `--ease-`, `--duration-`) with file and value; (2) `tailwind.config.{js,ts,mjs}` `theme.extend`; (3) CSS-in-JS themes (`theme.ts`, `tokens.ts`); (4) token files (`tokens.json`, `design-tokens.json`, Style Dictionary, W3C format); (5) core component library files (buttons, cards, inputs, nav, dialogs); (6) root global stylesheet; (7) live computed styles via browser tools when available to catch values tokens miss.

### Step 2: Auto-extract tokens and stage frontmatter

Draft the YAML frontmatter and section facts from discovered tokens:
- **Colors:** Group by role (Primary, Secondary, Tertiary, Neutral); omit Secondary and Tertiary if only one accent exists.
- **Typography:** Map observed sizes and weights to display, headline, title, body, and label roles with families and scale ratio.
- **Elevation, layout, shapes, and components:** Catalogue shadows (or state explicitly if flat with tonal layering), grid, breakpoints, spacing rhythm, radii, borders, and recurring component anatomy (shape, color, padding, and states). Stop at genuinely reused tokens and real components; never invent unused tokens or missing components.

### Step 3: Ask the user for qualitative language

Ask what cannot be auto-extracted in at most two structured rounds of up to three questions each (respecting lower harness limits), waiting between rounds:
- **Creative North Star:** One named metaphor (such as "The Editorial Sanctuary" or "The Lab Notebook") with 2 to 3 options that fit the product.
- **Overview voice:** Mood adjectives, 2 to 3 sentences of aesthetic philosophy, and confirmed visual anti-references.
- **Color character:** Descriptive names for key colors (suggesting 2 to 3 options per color).
- **Elevation and component philosophy:** Flat, layered, or lifted (ambient versus structural shadows), and component feel in one phrase.

### Step 4: Write DESIGN.md

Start with the staged YAML frontmatter, then write the markdown body using exact canonical headings:

```markdown
# Design System: [Project Title]

## Overview
**Creative North Star: "[Named metaphor]"**
[2-3 paragraphs from the North Star outward, confirmed visual rejections only, ending with a short **Key Characteristics:** bullet list.]

## Colors
[One-sentence palette character.]
### Primary / Secondary (optional) / Tertiary (optional) / Neutral
- **[Descriptive Name]** (#HEX or oklch): [Specific usage context and role.]
### Named Rules (optional)
**The [Rule Name] Rule.** [Memorable visual doctrine, aiming for 1 to 3 per section.]

## Typography
**Display / Body / Label-Mono Fonts:** [Family and fallback], plus 1 to 2 sentences on character.
### Hierarchy
- **Display / Headline / Title / Body / Label** (weight, size, line-height, tracking or measure): [Purpose.]

## Layout
[Grid, container behavior, density, breakpoints, and spacing rhythm with observed values only.]

## Elevation & Depth
[Shadows, tonal layering, or explicit "no shadows", plus **Shadow Vocabulary** (`box-shadow` value and usage) and optional Named Rules.]

## Shapes
[Corner radius strategy, borders, clipping, and recurring form language.]

## Components
Lead each existing component (Buttons, Chips, Cards, Inputs, Navigation, and any Signature Component) with a character line, then shape, color roles, padding, and hover, focus, active, error, and disabled states.

## Do's and Don'ts
Grounded in the incumbent system or confirmed user choices (never task-local rules), under `### Do:` and `### Don't:`, leading each bullet with **Do** or **Don't** and exact established values.
```

### Step 5: Confirm and refine

Show the full `DESIGN.md`, highlight creative naming and rules, and offer to refine any section. Your own write is already the freshest source for this session.

## Style guidelines

- Lead with descriptive language and place exact technical values in parentheses ("Gently curved edges (8px radius)" rather than raw class names like `rounded-lg`), explaining where and why each token is used.
- Use **Named Rules** (`**The [Name] Rule.**`) for memorable visual doctrines, hard language for real invariants, softer language for provisional choices, and grounded one-sentence audit tests where evidence is solid.
- Never redefine frontmatter token values in prose.
