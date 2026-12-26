# Design

## Status

- Direction: Warm craft
- The approved version is in `design/approval.lock.json`.

## Inputs the requirements do not give

- Brand: the name Morning Loaf; no logo yet. Warm, plain words.
- Platforms: a phone (390) for guests, a tablet (834) for the baker. English.
- Content extremes: five to nine breads a day, up to 90 orders, names of one word.

## Direction

Warm craft: a paper bag with a stamp on it. The crust of the bread is the colour of the brand, and everything else stays flour.

## Rationale

- Buttons are dark brown ink, not terracotta - because terracotta is close to the red of an error, and every button would look like a warning.
- The crust colour is only a band at the top, the chosen time and the tiles of the breads - because one brand colour in few places is remembered.
- Neutrals are the warm grey of flour - because a cold grey beside bread looks like a hospital.
- The baker's number is 60 px and stands first - because it is read from a step away, at four in the morning.
- Every button is 44 px or higher - because guests use a thumb and the baker has flour on the hands.
- A sold-out bread stays on the list - because a guest who does not find it asks whether it was ever there.
- Type steps by 1.2 in the text and by 1.41 in titles - because the titles carry the voice, and the text only has to be read.

## Principles

1. One next step on every screen.
2. Say what is not possible, where it would have been.

## Color

Text on flour has at least 7:1, white on the crust band 6.6:1. Status colours are for a state, never for decoration.

## Typography

Fraunces (SIL OFL) for titles, names and large numbers, DM Sans (SIL OFL) for everything else. Prices use tabular figures.

## Layout and density

One column on the phone, two on the tablet; a bar with the sum and the next step ends the screen.

## Components

app-shell, text, button, bread-card, stepper, order-bar, time-slot, field, order-line, bake-row, motif. Each has one job, see `design/system/inventory.json`.

## Motion

Only feedback, 120 ms. `prefers-reduced-motion` switches it off.

## Imagery and iconography

Five breads, drawn as flat shapes (`design/assets/`). Icons: Lucide.

## Voice and microcopy

Short sentences that a person at the counter would say.

## Accessibility

WCAG 2.2 AA. A full time says "Full", it is not only grey.
