# Questions for when you're back

## Does Squiggle work with your finger on this PC's touchpad?

Skipped on 2026-12-29, because it needs you at the touchpad.

- **To try:** hold Alt and draw an S. Spotify should open.
- **If nothing happens:** does the mini touchpad appear at the bottom left while you hold Alt, and does it show your line?
- **What is known:** Windows finds the touchpad and gives its size, 131 x 82 mm. Everything after that passed with simulated fingers. Real finger movement has never been seen, because nobody touched the touchpad while it was being measured.
- **To check without drawing:** run `cargo run --example probe` in the `windows` folder and move a finger around. "frames" should be more than 0.

## Is the 2 mm volume strip too narrow here?

It was carried over from the Mac. If sliding along the right edge does nothing, widen it in Settings under Volume edge.