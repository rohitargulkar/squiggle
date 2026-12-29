# Questions for when you're back

## 1. Install the fixes from the night of 2026-12-29?

The Squiggle that is running is still the version from before, because nothing was to be installed overnight. In the `windows` folder, run `.\install.ps1`. Your gestures are kept.

Until then, don't draw a new shape three times on a Chrome Incognito page. The old version saves that page's address.

## 2. Does Squiggle work with your finger on this PC's touchpad?

It needs you at the touchpad.

- **To try:** hold Alt and draw an S. Spotify should open.
- **If nothing happens:** does the mini touchpad appear at the bottom left while you hold Alt, and does it show your line?
- **What is known:** reports in this touchpad's own format are read correctly, to within 0.2 mm, and S, C, Y and N are recognised from them. What nobody has seen yet is Windows delivering such a report from a real finger.
- **To check without drawing:** run `cargo run --example probe` in the `windows` folder and move a finger around. "frames" should be more than 0.

## 3. Is the 2 mm volume strip too narrow here?

It was carried over from the Mac. If sliding along the right edge does nothing, widen it in Settings under Volume edge.

## Not checked, and why

- **The real Spotify, YouTube and Netflix, and skipping songs:** that would open windows or change what is playing.
- **The Mac version:** it only builds on a Mac. Nothing in it was changed.
- **Firefox:** it isn't installed here.
