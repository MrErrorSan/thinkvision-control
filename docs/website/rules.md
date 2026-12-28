---
paths:
  - "site/**"
  - "docs/website/**"
---

# Website rules

The site must not look or read like a page an AI made by default. Avoiding a list of clichés isn't enough: it only
leads to the next cliché. So decide from the product first, then use the list as a check.

## Decide from the product

- Every section starts from something true about this app: a monitor, its buttons, a slider, a real window.
- **The swap test.** Put Twinkle Tray's or Lunar's name on the page. If it still works, the page is too generic.
- Every colour has a job, and comes from the app, a monitor or a desk. Orange is the slider and the main action only.
- One memorable thing per page. Everything around it stays quiet.
- Fewer sections beat filler. Leave a section out when there is nothing real to put in it.

## Don't, and what to do instead

| Don't | Do |
|---|---|
| Purple or blue gradients, glows, blobs, glass, grid or star backdrops | Flat colour, or a drawing of the real thing |
| Cream with terracotta; near-black with one neon accent | Greys and blues from real monitors and daylight |
| Dark purple night sky (Twinkle Tray and Lunar both use it) | Anything else |
| Centred headline over three equal cards; bento grids | The product working, then rows, a table or a worked example |
| Hero, logos, features, stats, testimonials, pricing, FAQ | The order a visitor asks: what is it, will it work, how do I get it |
| A pill badge above the headline; small capitals above every heading | Just the heading |
| 01 / 02 / 03 labels; one coloured or italic word in a headline | Plain headings |
| Gradient text; giant statistics | Weight and size; the number inside a sentence |
| Emoji or a generic icon beside every feature | No icon, or the app's own |
| The same rounded, shadowed box around everything | Space, lines and alignment |
| Inter, Roboto, Geist, Space Grotesk, Instrument Serif; monospace labels | The site's chosen face; monospace for commands only |
| Fake window dots, invented screenshots | Real screenshots from `docs/screenshots` |
| Everything fading in on scroll, bouncing, hover lifts | Motion only when the visitor changes something |

## Words

- Plain and specific, as in the README. Not: elevate, unlock, seamless, effortless, powerful, supercharge, next-level,
  "Not just X, it's Y", or three adjectives in a row.
- Buttons say what happens: "Download for Windows", not "Get started".
- No em dashes.

## Show, don't tell

Visitors skim (Saad, 28 Dec 2026).

- Each section is a picture that explains itself, with a heading and at most a line or two. If the words can go, cut them.
- The setup download comes first and biggest. Terminal commands scare people who aren't technical, so they sit behind a
  link, for Linux, Mac and those who prefer them.
- The header stays in reach while scrolling.
- Scrolling tells the story: each picture shows the app doing something as the page moves. Nothing just fades in. The one
  thing that pulses is the knob of the first slider, and it stops once it's used.
- Without JavaScript, or with reduced motion, the same sections are still pictures.

## True things only

- No invented users, ratings, reviews, logos or numbers, on the page or in structured data.
- Say what isn't ready: the setup isn't code-signed, and the Mac version hasn't been tried on a real Mac.
- "Unofficial, not affiliated with Lenovo" stays on every page. Never use Lenovo's logo or look official.

## Before publishing

- Works at 390 px wide, by keyboard, with visible focus, with reduced motion, and without JavaScript (except the demo).
- Text contrast at least 4.5:1. No dead links, no `#` links that go nowhere.
- No trackers, no third-party requests; fonts are served from the site.
- Read each headline aloud. If a competitor could use it, rewrite it.
