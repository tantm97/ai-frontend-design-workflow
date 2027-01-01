# Design format: sound, film and moving pictures

Part of the design workspace format (`references/design-format.md`). Read it when a screen plays something: audio, video, an animated picture, a sound a script makes. What the rules for motion, captions and keyboard say stands in `references/web-interface-guidelines-visual.md` (Animation, Content & Accessibility) and the motion budget in `references/phase-direction.md`; this page says how to do it in a design.

## When it helps, and when not

- Sound: when listening is the job (a podcast, a lesson, a voice message, a preview of a song), or a short tone confirms something the person does without looking (a scan at a counter, a timer). Never as decoration, never the only sign that something happened: the screen shows it too.
- Film: when a movement explains more than a picture (a product in use, how to fold it). Not a stock film behind a headline.
- A moving picture: a few seconds of one small thing. A state change, a loading sign or an emphasis is CSS, not a file.
- Nothing moves or sounds without a reason you can say in one sentence. In doubt, a still picture.

## Where a file comes from

1. **The user gives it.** Copy it unaltered into `design/assets/media/`, with a plain name (`night-train.mp3`). For one screen of an approved design that is open again, put it into that screen's folder.
2. **You make it:** movement in CSS or inline SVG; a sprite sheet with `steps()`; a short tone with Web Audio (an oscillator and a gain that fades, in the click handler). These need no file and no licence.
3. **From the web only after a yes.** Show the user the address, the licence and the size, and ask. Then write the source, the author and the licence into the "Assets" part of DESIGN.md (the handoff asks for it too). Without a licence that allows the use, do not take it. Never link to a file on another server.

Until the real file is there, show a poster or a still, labelled as a placeholder; do not make up a speaker's voice or an interview.

## Formats and sizes

| What | Format | Aim for | `dfw lint` hints above |
|---|---|---|---|
| Sound | MP3 or M4A (AAC), or Opus in `.ogg`/`.opus`; WAV only for very short tones | 64-128 kbit/s | 5 MB |
| Film | MP4 (H.264, AAC), or WebM beside it as a second `<source>` | 720p, under 30 s in a screen | 10 MB |
| Moving picture | SVG or CSS; else a muted film; GIF, APNG or animated WebP only when small | under 300 KB | 1 MB |
| Captions | WebVTT (`.vtt`) | | |

A `.mov` is not served: save it as MP4. The limits are hints, no gate: git keeps every version of a file for good, and everybody who opens the screen loads it.

## In the page

```html
<figure data-dfw-id="episode.film">
  <video controls preload="metadata" playsinline width="1280" height="720" poster="../../assets/media/train.jpg" aria-label="The night train, 24 seconds">
    <source src="../../assets/media/train.mp4" type="video/mp4">
    <track kind="captions" srclang="en" label="English" src="../../assets/media/train.vtt" default>
  </video>
  <figcaption>The night train leaves at nine.</figcaption>
</figure>
```

- **Controls.** `controls` is right for most screens: keyboard, names and captions come with it. Draw your own only when the design needs it: a `<button>` whose name says what it does now ("Play the night train", then "Pause"), the time as text, and a labelled `<input type="range">` for the place, which the arrow keys move. Show its states: not started, plays, paused, loads, cannot be played. The look goes into a master, as for every component; its script goes into the screen, because masters bring none.
- **Never sound by itself.** `autoplay` only with `muted`, `loop` and `playsinline`, for a short film that is not needed to understand the screen; longer than 5 seconds it needs a button to stop it.
- **A poster** on every film, as wide and as high as the film. It is what the canvas, the pictures and the checks show.
- **Captions, or the text beside it:** a film with speech has a `<track>`, a sound with speech a transcript on the page or a link to it. A film that only decorates gets `aria-hidden="true"`.
- **For people who want less motion,** a still version. A picture: `<picture><source media="(prefers-reduced-motion: reduce)" srcset="../../assets/media/wave-still.png"><img src="../../assets/media/wave.gif" alt="…"></picture>`. A film: start it by script, and only when `matchMedia('(prefers-reduced-motion: no-preference)').matches`; the poster stays otherwise. CSS movement: inside `@media (prefers-reduced-motion: no-preference)`.
- **A sound from a script:** write its whole path in `new Audio("../../assets/media/chime.mp3")` or in a `data-` attribute, never in pieces put together, so dfw knows which file the screen uses (in a `data-` attribute it counts as one only with a folder in it). Make an `AudioContext` inside the click handler.

## What dfw does with it

- **Nothing plays in the canvas.** Films show their poster, animated pictures their first frame, SVG drawings the end of their movement; a small mark says Sound, Film or Moving picture, or shows a sign for it. Tell the user to open **Present** (P) to hear and see it.
- **Movement without an end rests in the canvas.** About two seconds after a frame has loaded, endless CSS animations, and one-time ones with more than 10 seconds to go, stand still and the loops of its scripts go on about once a second; the frame the user points at or has selected moves. So draw by time, not by counting frames, and cap the step of a simulation (`dt = Math.min(dt, 0.05)`): after a rest the step is long.
- **In Present** a page inside the page (`<iframe>`) stays silent, so put the player into the screen itself. A muted film may start by itself; sound waits for a click in the page, as in a browser. `play()` is refused before that: handle it, and show the button as not started.
- **Checks and pictures** (`dfw check`, `dfw shoot`, the comparison) show a film at its poster or first frame, a sound not started, the first frame of an animated picture, and the end of the movement of an SVG drawing. So the still state must look finished.
- `dfw lint` warns about a file that is not there, a large one, a film without a poster and sound that starts by itself. The approval covers the files, and the handoff lists them with size and length.
- It does not listen: whether captions match, a sound is too loud or a loop disturbs is for you and the user to judge in Present. Say so when you show the screen.
