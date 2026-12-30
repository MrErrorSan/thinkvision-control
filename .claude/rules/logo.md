---
paths:
  - "assets/brand/**"
  - "docs/mocks/logo/**"
---

# Logo and app icon rules: ThinkVision Control

Read this before drawing or changing the logo, the app icon or the tray icon.

## This logo

- **Approved:** the monitor with the orange dot, in `assets/brand/`. It stays as drawn, including its shading and its separate one-colour
  tray glyphs, which were approved before these rules.
- Never use or imitate Lenovo's or ThinkVision's logo.
- The rules below are for changes the owner asks for.

## The idea

- The mark is one object from the product's idea, with its own outline. Someone who hasn't read the brief can name it at 48 px.
- Write down "the thing you'd remember is ___". If the answer is "it's clean", redraw.
- **Simple isn't crude.** Aim for the middle: true proportions and one or two telling cuts. Not a bare shape, and not an illustration.
- A familiar object is fine when the drawing is its own. The stock drawing of it isn't.
- No filled tile behind the mark. No initial in a rounded square. No shield, padlock, globe, bulb, leaf, swoosh, sparkle, ring with a hole
  or thin-line icon-set look. No gradients, glow or shadows.

## How to draw it

1. Study the real object in several photos. Write its proportions as ratios. Never trace a photo you have no right to, or another logo.
2. Describe each construction in words, then draw at least 6 that differ in outline. All black, about 5 shapes at most.
3. Render them on one sheet at real pixel sizes and look at the picture. Never judge from the code.
4. Drop the weak ones. If fewer than 3 survive, draw new ones. After 3 rounds of fixes without a clear gain, redraw.
5. Fix 16 px first, then 24, then check 256. Colour comes last.

## Geometry

- `viewBox="0 0 48 48"`. Main edges on multiples of 6 and smaller ones on multiples of 3, so that they land on whole pixels.
- Nothing essential is thinner than 3 units. Main strokes and gaps are about 6.
- Compute coordinates and tangents. **Parts that touch must join exactly:** check every join at 8 times zoom.
- Curve points sit at the top, bottom, left and right of a curve, with straight handles. Use as few points as possible.
- Round forms go 1 to 3% past flat ones. Horizontals are slightly thinner than verticals. Centre by eye, not by the box.
- Corner radii are the same everywhere (2 outside, 1 inside), unless the object gives a reason.
- Holes are real holes (`fill-rule="evenodd"`), never painted white. No text, raster images or filters in the SVG.

## Colour and sizes

- At most 3 colours, each with a reason. At least half of the mark reaches 3:1 on both a light and a dark taskbar.
- One design at every size. Don't keep a detailed large version and a simpler small one.
- Render each size from the SVG, not by shrinking one big picture: 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96 and 256 in the
  `.ico`.
- No large area of pure red, yellow or green in the tray, where those mean a status.

## Before showing it

Each check has a picture that you looked at:

- **Sizes:** 16, 24, 32, 48 and 256 px, on light and dark.
- **Places:** taskbar, tray, title bar, browser tab and installer.
- **One colour:** all black on light, and all white on dark.
- **Blur:** the outline still differs from its neighbours, and no part turns into a lump.
- **A fresh viewer** names the object with no hint. Then ask what else it could be: a face, a letter, a body part, a sign.

Show 3 to 5 options, each with its weak spot, and recommend one. Never show a round you would advise against. The owner picks, and
nothing replaces the current logo before that. After a rejection, write down the owner's words, why it missed and what changes.
