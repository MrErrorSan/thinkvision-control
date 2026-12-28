# Website: spec and plan

A small static site for ThinkVision Control on GitHub Pages, so people searching for a way to change their monitor's
brightness from the computer can find it, see it work, and install it.

**Status:** live since 28 Dec 2026, with the look Saad approved in [round 4](mocks/r4/index.html). An earlier version from
mock A went up the same day before its look was approved, and was taken down.

## Decided

1. **Mock 1, "sit down"**, reworked in round 4: one lit desk, pictures over text, the setup before the terminal, a header
   that stays, and the app icon ([how it got there](mocks/FLAWS.md)). A new look goes live only after Saad approves it.
2. **How many pages?** Recommended: the landing page plus three help pages (A4). One page can only answer one search
   well; the help pages answer the questions people actually type.
3. **Address.** Recommended: `https://mrerrorsan.github.io/thinkvision-control/`, free. A custom domain can come later;
   GitHub redirects the old address.
4. **The rules are in git** as [rules.md](rules.md), because `.claude/` is ignored.

## Goals

- Rank for searches such as "change external monitor brightness Windows 11", "DDC/CI not working" and "switch monitor
  input from keyboard".
- A visitor knows within one screen what the app does, and can install it from the page.
- It looks made for this app, by the [website rules](rules.md).

**Not goals:** a blog, analytics, translations, a framework or build step. **Never:** invented reviews or ratings, or
anything that looks like an official Lenovo page.

## Acceptance

- **A1** The landing page matches the chosen mock on desktop and at 390 px, and shows all three screens at every width.
- **A2** The demo works by mouse, touch and keyboard. Without JavaScript the page still reads completely and installs.
  Scrolling tells the story: the day passes at the desk, the keys switch the monitor, the signal runs along the cables.
  With reduced motion or no JavaScript these are still pictures.
- **A3** Every fact and command matches the README. Downloads go to
  `releases/latest/download/ThinkVisionControl-Setup.exe`, which the release workflow adds, so releases need no site edit.
- **A3b** Visitors on Linux see the Linux command, archive and buttons; everyone else sees Windows. Each has a link to the
  other. The page asks the browser; nothing is sent anywhere.
- **A4** Three help pages, each answering one search, drawn from the guide:
  - Change an external monitor's brightness in Windows 11
  - DDC/CI isn't working: what to check
  - Switch a monitor's input from the keyboard
- **A5** Each page has its own title, description, canonical address and social preview image, and the site has a
  sitemap.
- **A6** `SoftwareApplication` data with price 0 and the supported systems, and no rating.
- **A7** No third-party requests. Lighthouse scores 95 or more for performance, accessibility and SEO.
- **A8** A push to `main` that changes `site/` publishes it; nothing else in the repo is published.

## Decisions

- **Hand-written HTML and CSS in `site/`.** Four pages don't need a generator.
- **Published by a GitHub Actions workflow,** not from `/docs`: that would publish internal specs and mocks too.
- **The search phrase goes in the title and first paragraph,** with the app's name after it. Nobody searches for the
  name yet, and "ThinkVision" searches lead to Lenovo.

- **Familjen Grotesk** for all text: sturdy and a little odd in its curves, close to the lettering on office equipment,
  and not one of the usual website faces. Open licence, served from the site.

## Limits to know about

- Google shows star-style app results only for apps with real ratings or reviews, so this site won't get them.
- `robots.txt` counts only at the root of a host, so a project site can't have its own. The sitemap is submitted in
  Google Search Console instead, which needs Saad's Google account.
- A new site takes time to rank. Links help most: the repo's website field, the README, winget, and listings such as
  AlternativeTo.

## Plan

1. `site/index.html`, `site/style.css`, fonts and images, from the chosen mock (A1, A2, A3).
2. The three help pages (A4).
3. Titles, descriptions, canonical addresses, preview image, sitemap and app data (A5, A6).
4. `.github/workflows/pages.yml`, publishing only `site/` (A8).
5. Check: every link, both widths, keyboard, no JavaScript, reduced motion, Lighthouse (A2, A7).
6. With Saad's go-ahead: push, turn on Pages, and set the repo's website field to the new address.
7. After it's live: add the site to Search Console and submit the sitemap (Saad).
