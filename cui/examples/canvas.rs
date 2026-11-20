//! One software-rendered frame, no window.
//!
//! On the desktop this prints the buffer size and exits. On
//! `wasm32-unknown-emscripten` it is the same call: copy `rgba` to a canvas.
//! The windowed examples (`hello`, `gallery`, …) are desktop-only.

use cui::Context;

fn main() {
    let mut ctx = Context::new(640., 400., 1.).expect("could not create a software context");
    let (w, h, rgba) = ctx
        .frame(1. / 60., |ui| {
            ui.heading("Hello", 2);
            ui.text("This frame is an RGBA buffer.");
            let _ = ui.button("OK");
        })
        .expect("could not rasterize the frame");
    println!("{w}x{h} rgba8, {} bytes", rgba.len());
}
