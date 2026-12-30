# How smooth is a photo wall under glass?

A small throwaway Tauri app, not part of Seren itself. It answers one question: can Tauri's WebView scroll 1,204 thumbnails smoothly with frosted glass on top?

The thumbnails are fake photos made by the program, the same on every machine. It does not read your library or touch your wallpaper.

## Build

The first run makes the thumbnails, about 20 seconds and 100 MB, in `cache/`.

```sh
cargo build --release
```

## Try it by hand

Scroll, drag the slider at the bottom right, and turn off Glass to compare. The text at the bottom left is the frame rate as the page sees it.

```sh
./target/release/wall-glass
```

## Automatic measurements

The window scrolls by itself, stays on top, and closes when done. Results go to `results/`. While it runs, leave the window alone and do not compile anything.

| To measure | Command | Time |
| --- | --- | --- |
| Speed of scrolling and zooming | `WALL_RUN=suite ./run.sh name` | about 1 minute |
| Gaps during a very fast flick (Mac only) | `WALL_RUN=blank ./run.sh name` | about 30 seconds |
| Memory over three minutes | `WALL_RUN=soak WALL_SECONDS=185 ./run.sh name 230` | about 3 minutes |

Other switches:

- `WALL_SIZE=1920x1040`: window size.
- `WALL_ONLY='size 1|zoom'`: run only the tests whose names match.
- `WALL_MODE`: how the wall is built. With `flat` (the default) every picture is its own layer and zooming only changes the transform. `layer`, `row` and `naive` are older ways kept for comparison.
- `WALL_OVER=0.4`: how many screen heights to load ahead above and below.
- `WALL_NO_UNDER=1`: turn off the average color blocks behind the wall.
- A name ending in `b` measures without glass first and with glass second, to rule out the effect of the order.

## Reading the numbers

- **screen**: on every display refresh, whether the scrolled layer really moved. Look only at the long stalls (two frames or more in a row). The percentage of single stuck frames is not a dropped frame rate: moving the sampling time with `WALL_PHASE=milliseconds` takes the same scroll from 2% to 24%.
- **page**: the interval of `requestAnimationFrame`, which reflects only the main thread. WebKit does not scroll on the main thread, so frames dropped by the page do not have to be visible.
- **gaps**: captures its own window while scrolling and measures how much of it is background. This is separate from the speed tests, because capturing slows things down.

## Windows

The same code should compile as is, but nobody has tried. On Windows there are no simulated scroll gestures, no memory figures and no gap check, only scripted scrolling, zooming and trying it by hand.
