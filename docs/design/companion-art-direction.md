# Companion art direction

Status: specification. No concept art, model or animation exists yet.

## Identity

An original character that belongs to Psytify. Art direction: contemporary Japanese illustration, Japanese independent music culture, subtle visual kei influence, minimalist silhouette, editorial illustration, selected 2000s aesthetics. Toon-shaded (anime-informed), but it must not read as a generic anime mascot and must never copy an existing commercial character. Identity, proportions, silhouette, colours, expressions and animation states stay consistent.

## Style reference (owner, 2026-12-08)

The owner's reference is the original idea of Hatsune Miku: the vocaloid, digital-idol genre. The Companion takes the genre, never the character. Crypton's character, name, twin-tail silhouette, outfit and exact colour scheme are not used.

What we take from the genre:
- Clean anime line and flat cel shading.
- A futuristic, music-made-visible outfit: headphones, light details, interface or equaliser motifs worked into the clothes.
- One signature colour, teal or mint, set against Psytify's goth blacks.

The logo's closed, listening eye (D-059: Kaki, the persimmon in headphones) is the Companion's face language.

## States (required)

Idle, listening, thinking, speaking, happy, focused, sleeping, loading, error.

## Intensity

The Companion is Expressive on the home and in the player, and drops to Quiet during ordinary tasks (settings, forms, library work). It never blocks navigation, playback or content.

## Production

1. Research and three concepts (silhouette, personality, face language, outfit, palette).
2. Choose one; reference sheet, expression sheet, poses.
3. Model and toon shading in Blender (headless `bpy` where possible). Palette stays within the canonical tokens plus a documented character palette.
4. Bake clips per state; a state machine in GPUI plays them.
5. Real-time rendering inside GPUI only after a spike proves it stable.

## Rendering boundary

The interface is entirely native GPUI. The 3D avatar may be rendered or composited outside the GPUI renderer if in-GPUI 3D is unstable (owner decision, 2026-12-08). GPUI currently has no native 3D path: images go through a CPU atlas, and zero-copy external textures exist only as an upstream proposal.

## Conversation

Optional feature, off by default, served by a separate TypeScript service behind `/v1/companion/` (see `restyle-master-plan.md` section 6c). Without it the Companion stays reactive to music and touch.
