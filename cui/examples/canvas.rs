//! Interactive CUI demo in an HTML `<canvas>`.
//!
//! On `wasm32-unknown-emscripten` in a browser this mounts onto `#canvas`
//! (see `cui/examples/canvas.html`) via [`cui::Canvas`]. Without a DOM (for
//! example under Node.js or on desktop) it falls back to rendering a single
//! software frame with [`cui::Context`] and printing the buffer size.
//!
//! Build and serve from the repository root:
//!
//! ```sh
//! cargo build -p cui-rs --target wasm32-unknown-emscripten --example canvas
//! python3 -m http.server 8000
//! # open http://127.0.0.1:8000/cui/examples/canvas.html
//! ```

use cui::{
    Accent, Align, Badge, Button, ButtonVariant, Card, Column, Context, ControlSize, Input, Row,
    Scroll, Size, Slider, ThemeMode, Tone, Ui,
};

struct Demo {
    clicks: u32,
    notifications: bool,
    compact: bool,
    volume: f32,
    draft: String,
    accent_idx: i32,
    items: Vec<(String, bool)>,
    theme_synced: bool,
    dark: bool,
}

impl Demo {
    fn new() -> Self {
        Self {
            clicks: 0,
            notifications: true,
            compact: false,
            volume: 64.,
            draft: String::new(),
            accent_idx: 1,
            items: vec![
                ("Render CUI frames into an HTML <canvas>".into(), true),
                ("Pointer, wheel, keyboard & clipboard input".into(), true),
                ("Try typing above and pressing Enter".into(), false),
                ("Drag the slider or toggle Dark mode".into(), false),
                ("Scroll this list with your mouse wheel".into(), false),
                ("Resize the browser window for HiDPI".into(), false),
            ],
            theme_synced: false,
            dark: false,
        }
    }

    fn frame(&mut self, ui: &mut Ui) {
        if !self.theme_synced {
            self.dark = ui.theme_mode() == ThemeMode::Dark;
            self.theme_synced = true;
        }

        const ACCENTS: [(&str, Accent); 6] = [
            ("Neutral", Accent::Neutral),
            ("Violet", Accent::Violet),
            ("Blue", Accent::Blue),
            ("Green", Accent::Green),
            ("Amber", Accent::Amber),
            ("Rose", Accent::Rose),
        ];

        let pad = if self.compact { 16. } else { 28. };
        let gap = if self.compact { 12. } else { 18. };

        ui.scroll(
            &Scroll { id: Some("canvas-root"), width: Size::FILL, height: Size::FILL, pad, gap, ..Default::default() },
            |ui| {
                ui.column(
                    &Column { width: Size::FILL, max_width: 760., gap, ..Default::default() },
                    |ui| {
                        // Header
                        ui.row(
                            &Row { width: Size::FILL, align: Align::Center, gap: 12., wrap: true, ..Default::default() },
                            |ui| {
                                ui.column(&Column { gap: 4., ..Default::default() }, |ui| {
                                    ui.heading("CUI in a <canvas>", 2);
                                    ui.secondary("Software-rasterized WebAssembly UI — zero DOM widgets.");
                                });
                                ui.spacer();
                                ui.badge_with(
                                    format!("{} clicks", self.clicks),
                                    &Badge { tone: Tone::Accent, dot: true, ..Default::default() },
                                );
                                if ui.switch("Dark", &mut self.dark) {
                                    ui.set_theme(if self.dark { ThemeMode::Dark } else { ThemeMode::Light });
                                }
                            },
                        );

                        // Controls card
                        ui.card(
                            &Card { width: Size::FILL, pad: 20., gap: 14., ..Default::default() },
                            |ui| {
                                ui.label("Controls");
                                ui.row(&Row { gap: 8., align: Align::Center, wrap: true, ..Default::default() }, |ui| {
                                    if ui.button_with(
                                        "Click me",
                                        &Button { variant: ButtonVariant::Primary, ..Default::default() },
                                    ) {
                                        self.clicks += 1;
                                    }
                                    if ui.button_with(
                                        "Reset",
                                        &Button { variant: ButtonVariant::Outline, ..Default::default() },
                                    ) {
                                        self.clicks = 0;
                                    }
                                    ui.gap(8.);
                                    ui.switch("Notifications", &mut self.notifications);
                                    ui.checkbox("Compact", &mut self.compact);
                                });

                                ui.slider_with(
                                    "Progress",
                                    &mut self.volume,
                                    0.,
                                    100.,
                                    &Slider { show_value: true, format: Some("%.0f%%"), ..Default::default() },
                                );
                                ui.progress(self.volume / 100.);

                                let labels: Vec<&str> = ACCENTS.iter().map(|(l, _)| *l).collect();
                                if ui.segmented("accent", &labels, &mut self.accent_idx) {
                                    if let Some(&(_, accent)) = ACCENTS.get(self.accent_idx as usize) {
                                        ui.set_accent(accent);
                                    }
                                }
                            },
                        );

                        // Input & interactive checklist card
                        ui.card(
                            &Card { width: Size::FILL, pad: 20., gap: 12., ..Default::default() },
                            |ui| {
                                ui.label("Keyboard, Clipboard & Scrolling");
                                let mut submit = false;
                                ui.row(&Row { width: Size::FILL, gap: 8., align: Align::Center, ..Default::default() }, |ui| {
                                    let flags = ui.input_with(
                                        "draft",
                                        &mut self.draft,
                                        &Input {
                                            placeholder: Some("Add an item and press Enter..."),
                                            clearable: true,
                                            width: Size::FILL,
                                            ..Default::default()
                                        },
                                    );
                                    if flags.submitted() {
                                        submit = true;
                                    }
                                    if ui.button_with(
                                        "Add",
                                        &Button { variant: ButtonVariant::Primary, ..Default::default() },
                                    ) {
                                        submit = true;
                                    }
                                });

                                if submit {
                                    let trimmed = self.draft.trim();
                                    if !trimmed.is_empty() {
                                        self.items.insert(0, (trimmed.to_string(), false));
                                        self.draft.clear();
                                    }
                                }

                                ui.separator();

                                let mut remove_idx = None;
                                ui.scroll(
                                    &Scroll {
                                        id: Some("items-scroll"),
                                        width: Size::FILL,
                                        height: Size::px(180.),
                                        gap: 6.,
                                        fade_edges: true,
                                        ..Default::default()
                                    },
                                    |ui| {
                                        for (i, (text, done)) in self.items.iter_mut().enumerate() {
                                            ui.row(
                                                &Row { width: Size::FILL, align: Align::Center, gap: 8., ..Default::default() },
                                                |ui| {
                                                    ui.checkbox(format!("{text}##item-{i}"), done);
                                                    ui.spacer();
                                                    if ui.button_with(
                                                        format!("Remove##rm-{i}"),
                                                        &Button {
                                                            variant: ButtonVariant::Ghost,
                                                            size: ControlSize::Sm,
                                                            ..Default::default()
                                                        },
                                                    ) {
                                                        remove_idx = Some(i);
                                                    }
                                                },
                                            );
                                        }
                                    },
                                );
                                if let Some(i) = remove_idx {
                                    self.items.remove(i);
                                }
                            },
                        );
                    },
                );
            },
        );
    }
}

fn run_headless(demo: &mut Demo) {
    let mut ctx = Context::new(640., 400., 1.).expect("could not create a software context");
    let (w, h, rgba) = ctx
        .frame(1. / 60., |ui| demo.frame(ui))
        .expect("could not rasterize the frame");
    println!("{w}x{h} rgba8, {} bytes", rgba.len());
}

fn main() {
    #[cfg(target_os = "emscripten")]
    {
        let mut demo = Demo::new();
        let mounted = cui::Canvas::run(
            &cui::CanvasDesc {
                title: Some("CUI Canvas"),
                accent: Accent::Violet,
                follow_system_theme: true,
                ..Default::default()
            },
            move |ui| demo.frame(ui),
        );
        if !mounted {
            let mut fallback = Demo::new();
            run_headless(&mut fallback);
        }
    }

    #[cfg(not(target_os = "emscripten"))]
    {
        let mut demo = Demo::new();
        run_headless(&mut demo);
    }
}
