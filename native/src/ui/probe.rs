use super::*;
use eframe::egui::Event as Input;
use std::{collections::VecDeque, time::Instant};
#[derive(Default)]
pub struct Probe {
    queue: VecDeque<Input>,
    last: Option<Instant>,
}
impl Probe {
    pub fn tick(&mut self, ctx: &Context, raw: &mut RawInput) {
        let Some(folder) = std::env::var_os("UTOOLS_NATIVE_TEST_DIR") else {
            return;
        };
        let root = PathBuf::from(folder);
        let input = root.join("probe.txt");
        ctx.request_repaint_after(Duration::from_millis(20));
        raw.focused = true;
        if self.last.is_some_and(|t| t.elapsed().as_millis() < 65) {
            return;
        }
        if self.queue.is_empty() {
            let Ok(spec) = std::fs::read_to_string(&input) else {
                return;
            };
            let _ = std::fs::remove_file(input);
            let mut parts = spec.split_whitespace();
            match parts.next() {
                Some("click") => {
                    let (Some(x), Some(y)) = (
                        parts.next().and_then(|n| n.parse().ok()),
                        parts.next().and_then(|n| n.parse().ok()),
                    ) else {
                        return;
                    };
                    let pos = pos2(x, y);
                    self.queue.push_back(Input::PointerMoved(pos));
                    for pressed in [true, false] {
                        self.queue.push_back(Input::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
                Some("key") => {
                    let key = if parts.next() == Some("13") {
                        Key::Enter
                    } else {
                        Key::Escape
                    };
                    for pressed in [true, false] {
                        self.queue.push_back(Input::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        })
                    }
                }
                Some("text") => self
                    .queue
                    .push_back(Input::Text(parts.collect::<Vec<_>>().join(" "))),
                _ => {}
            }
        }
        if !self.queue.is_empty() {
            raw.events.extend(self.queue.drain(..));
            self.last = Some(Instant::now())
        }
    }
}
