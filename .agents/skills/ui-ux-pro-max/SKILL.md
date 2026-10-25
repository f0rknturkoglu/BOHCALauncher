---
name: ui-ux-pro-max
description: >-
  Elite UI/UX Design System and Desktop App Interface Architecture Skill.
  Enforces modern design tokens, 4/8/12/16/24/32 spacing grid, consistent button hierarchy,
  Playnite/Steam/Heroic gaming launcher layouts, WCAG 2.1 AA accessibility, and native desktop UI polish.
---

# UI/UX Pro Max Design System & Desktop UX Architect

## Core Design Principles

1. **Hierarchy & Intentionality:**
   - Every screen has one clear primary call to action (CTA).
   - Secondary actions are subdued (outline or ghost).
   - Tertiary and contextual actions live in dropdowns or clean menu bars.

2. **Spatial Cadence & Spacing Grid:**
   - Strict 4px / 8px spacing rhythm:
     - Tight gap: 4px
     - Component gap: 8px
     - Section padding: 12px or 16px
     - Container margin: 20px or 24px
     - Major section break: 32px

3. **Button Sizing & Visual Hierarchy:**
   - **Hero / Primary CTA:** 40px – 44px height, bold weight, high contrast accent fill (e.g. Play / Install).
   - **Standard Action:** 32px – 34px height, 13.5px font, 12px horizontal padding, 6px-8px radius.
   - **Compact / Secondary:** 26px – 28px height, 12px font, 8px horizontal padding, 4px-6px radius.
   - **Icon Button:** Square bounds (28x28, 32x32, 36x36), perfectly centered icon, subtle hover background.

4. **Card & Container Geometry:**
   - Soft, modern radii:
     - Badges / Pills: 9px (half-height pill)
     - Small cards & inputs: 6px – 8px
     - Grid cards: 10px with 1px subtle inner border
     - Bento & Hero containers: 12px with surface elevation stroke

5. **Desktop Game Launcher Benchmarks (Playnite / Helium / Daze / Steam / Heroic):**
   - **Cover Cards:** 3:4 or 2:3 vertical grid aspect ratio, hover elevation, quick-action overlay, playtime / install badge.
   - **Hero Backdrop:** Immersive wide background artwork with linear gradient fade to surface background.
   - **Inline HowLongToBeat:** Clear completion badges (Main Story, Extra, Completionist) without clutter.
   - **Uninstalled Representation:** Slashed controller icon + muted status text so users instantly distinguish playable games from library entries.
   - **Responsive Resizing:** Container items must adapt smoothly with `available_width()`, wrapping in 2, 3, or 4 columns, never bursting out of panels.
