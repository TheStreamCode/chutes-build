# Brand prompts

Status: the maintainer selected the **drop-v3** direction on 2026-12-17. Its
files live in `assets/chutes/brand/drop-v3/`: horizontal logo, 3D app icon,
mascot and README hero (16:9 and 2:1). The prompts below remain as the
recorded brief that produced that round. On 2026-12-19 a bespoke README cover,
**readme-v4**, was generated with Gemini Nano Banana 3 through OpenRouter in
ComfyUI; its art-only base, CSS typography source and fonts live in
`assets/chutes/brand/readme-v4/`.

Working prompts for a new Chutes Build logo, 3D icon and README hero, written
2026-12-17 against the current [chutes.ai](https://chutes.ai/) visual language
(also its [pricing](https://chutes.ai/pricing/) and [models](https://chutes.ai/models/)
pages): warm paper, deep ink, copper and pale-blue accents, fine isometric
technical illustration, generous negative space. These replace the older
mint/cyan terminal look in the social preview.

Generate the art without lettering where a model renders text unreliably, and
set the wordmark and copy as vector or HTML/CSS. A generated README hero is an
addition, not a replacement for the TUI screenshot: re-capture that from the
current binary, never retouch it.

## Primary logo, flat horizontal lockup

```text
Primary logo lockup for "chutes build", a terminal coding agent for the Chutes ecosystem.
Original symbol: two thick parallel rails sweep diagonally down and turn into one solid
square build-block; the negative space between them suggests a subtle letter C. To its
right, the wordmark "chutes build" in lowercase, wide editorial grotesque sans,
medium-bold, slightly open tracking. Flat vector. Palette: warm cream paper #f3f0e8,
deep ink #191e23 for symbol and lettering, one thin copper #e4ae80 accent on the inner
rail, optional tiny pale-blue #96b4ff detail. Match the current chutes.ai visual
language: calm, editorial, technical, premium, generous negative space, precise geometry.
Centered horizontal lockup on a 4:1 canvas with wide clear margins. No gradients, no
glow, no shadow, no 3D, no mockups, no tagline, no extra text, no existing Chutes,
other company marks or wordmarks. Must stay legible at 24 px. If the lettering is unreliable,
generate the symbol alone and set the wordmark as vector type later.
```

## Icon, 3D style

```text
3D app icon for "chutes build" in the current chutes.ai art direction. One rounded-square
(squircle) tile, 1024x1024, deep ink #191e23 matte ceramic with faint paper grain and
a softly bevelled edge. Centered: the same original mark — two thick warm-cream #f2ede3
rails descending like a chute, folding into a small stack of three chamfered build
blocks; one thin copper #e4ae80 inlay along the inner rail, a restrained pale-blue
#96b4ff rim light from the upper right. Sculptural architectural-model feel: precise,
tactile, understated. Three-quarter isometric view, soft contact shadow, 18% safe
margin. No lettering, no text, no terminal window, no keyboard, no sparkles, no robots,
no neon, no glassmorphism, no lens flares, no busy background; the silhouette must
read at 32 px.
```

## README hero, art only

```text
Wide README hero illustration, 1600x800, in the current chutes.ai editorial-technical
style. Warm cream paper #f3f0e8 background with very subtle paper grain and a thin ink
rule near the top. Keep the left 55% completely empty for typography. On the right,
one precise isometric line drawing in deep ink #191e23: a long double-rail chute
descends from upper left and ends over a neat stack of three chamfered blocks; a single
continuous copper #e4ae80 line runs down the chute and one pale-blue #96b4ff face
catches a block edge. Sparse measurement ticks and tiny registration marks, no labels.
Generous negative space; calm, expensive, engineering-precise. No text, no logos, no
wordmark, no UI screenshot, no people, no gradients, no glow, no stock 3D render, no
brain or circuit motifs. Must crop well to 2:1 and 16:9.
```

Overlay in CSS, not in the image: eyebrow monospace `❯ chutes-build`; title
`Chutes Build`; subtitle `Terminal coding agent for the Chutes ecosystem.`;
chips `no telemetry`, `no phone-home`, `no self-update`, `Rust`, `Apache-2.0`;
footer `github.com/TheStreamCode/chutes-build`. Do not add speed claims until
they are measured. For the dark variant swap paper and ink and keep the copper
and pale-blue accents.

Site reference values from the live pages: paper `#191e23`, field `#242b31`,
ink `#f2ede3` in dark mode and warm cream `#f3f0e8` in light mode; copper
`#e4ae80`, pale blue `#96b4ff`, success `#9ccdad`.

## README cover v4, Nano Banana 3

Generated on 2026-12-19 with Gemini Nano Banana 3 through OpenRouter in ComfyUI,
at 2K, 16:9, opaque. The model returned a 2720x1530 art-only master. The title,
eyebrow, tagline, chips and footer are live HTML/CSS vector typography, not
generated pixels. `hero.html` composes that typography over `hero-art.png`
using the bundled OFL fonts (Manrope, Instrument Serif, JetBrains Mono); the
published README asset is the 93-quality WebP render.

```text
Create a wide premium README hero illustration for Chutes Build, a terminal
coding agent for the Chutes ecosystem. Use this original mascot: a small
friendly square terminal with rounded corners, deep-ink body #191e23, a soft
warm-cream face plate #f3f0e8 across its top with two rounded vertical ink eyes
and a small curved smile, and a copper-orange prompt chevron with a short
underscore on its dark screen. The terminal drifts down beneath a wide
scalloped copper parachute canopy #e4ae80 with fine ink seam lines and thin
pale-blue #96b4ff cords. Elevated art direction: high-end editorial paper-craft
in a tactile premium 3D style, warm cream fine-grain paper background #f3f0e8,
matte cut-paper layers, soft ambient shadows, crisp deep-ink outlines,
restrained copper and pale-blue accents. Build a tiny clever world at the
right: a few stacked floating cream file cards, a deep-ink terminal window tile
with a handful of minimal abstract code lines, a small copper cursor, tiny
pale-blue code brackets, sparse measuring ticks and registration marks. Leave
the left 55 percent calm and completely empty as warm cream negative space for
clean typography to be added later; include only the thin ink rule near the top
edge of the canvas. Palette strictly #f3f0e8, #191e23, #e4ae80, #96b4ff. No
text, no letters, no words, no numbers, no logos, no watermarks, no neon, no
dark background, no glowing holograms, no generic robots. One cohesive
horizontal composition with generous breathing room, confident editorial
illustration, crisp at large size.
```

Cover typography: eyebrow `❯ chutes-build` in JetBrains Mono; two-line
`Chutes / Build.` title in Manrope 800 with a copper circular period; tagline
`A Chutes-native terminal coding agent.` in Instrument Serif, second half
italic; chips `no telemetry`, `no phone-home`, `no self-update`, `Rust`,
`Apache-2.0`; footer `github.com/TheStreamCode/chutes-build` with
`Open source · MCP · ACP`.
