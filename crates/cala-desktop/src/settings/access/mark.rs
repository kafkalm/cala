use super::*;
use std::{sync::Arc, time::Instant};
use wave::{EDGE, Wave};

pub(super) struct Mark {
    number: u32,
    wave: Option<Arc<Wave>>,
    dark: bool,
    frame: Option<Entity<Arc<RenderImage>>>,
    last: Option<Instant>,
    elapsed: f32,
    drawing: bool,
}

impl Mark {
    pub(super) fn from_code(code: &str, cx: &mut Cx) -> Option<Entity<Self>> {
        if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number = code.parse().ok()?;
        Some(cx.new(|_| Self {
            number,
            wave: None,
            dark: false,
            frame: None,
            last: None,
            elapsed: 0.,
            drawing: false,
        }))
    }
}

impl Render for Mark {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = Theme::global(cx).is_dark();
        let animate = !cx.reduce_motion() && w.is_visible();
        if !self.drawing && (animate || self.frame.is_none() || self.dark != dark) {
            self.drawing = true;
            let wave = if self.dark == dark {
                self.wave.clone()
            } else {
                None
            };
            let number = self.number;
            let elapsed = self.elapsed;
            let last = self.last;
            // Only one raster in flight. The view disappears with the invitation.
            cx.spawn(async move |weak, cx| {
                if let Some(last) = last {
                    cx.background_executor()
                        .timer(Duration::from_secs_f32(1. / 30.).saturating_sub(last.elapsed()))
                        .await;
                }
                let now = Instant::now();
                let elapsed = (elapsed
                    + last.map_or(0., |t| now.duration_since(t).as_secs_f32().min(0.1)))
                    % 8.;
                let (wave, frame) = cx
                    .background_executor()
                    .spawn(async move {
                        let wave = wave.unwrap_or_else(|| Arc::new(Wave::new(number, dark)));
                        let pixels = image::RgbaImage::from_raw(
                            EDGE as u32,
                            EDGE as u32,
                            wave.frame(elapsed),
                        )
                        .unwrap();
                        (
                            wave,
                            Arc::new(RenderImage::new([image::Frame::new(pixels)])),
                        )
                    })
                    .await;
                let _ = weak.update(cx, |mark, cx| {
                    mark.wave = Some(wave);
                    mark.frame = Some(rich::frame_view(frame, cx));
                    mark.last = Some(now);
                    mark.elapsed = elapsed;
                    mark.dark = dark;
                    mark.drawing = false;
                    cx.notify()
                });
            })
            .detach();
        }
        div()
            .size_full()
            .when_some(self.frame.as_ref(), |v, frame| {
                v.child(img(frame.read(cx).clone()).size_full())
            })
    }
}
