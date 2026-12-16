//! The simulated helios-api's LED manager (HeliOS `docs/led-states.md`): the states' looks, kept and restored, and
//! the one ask a person may have for the ring. It draws nothing: what the ring would show is its status.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The looks the image ships, by state (HeliOS `helios-api` `led.rs`).
const SHIPPED: [(&str, &str); 6] = [
    ("idle", "breathe #0040ff period=4000 brightness=31"),
    ("looking", "comet #00c8ff period=1200 tail=6 brightness=31"),
    ("target", "solid #00ff40 brightness=38"),
    ("fault", "halves #ff8000 #000000 period=1000 brightness=38"),
    ("illuminate", "solid #ffffff brightness=96"),
    ("off", "off"),
];
/// The shapes Lemnos draws.
const SHAPES: [&str; 10] = [
    "off", "solid", "blink", "chase", "bar", "breathe", "fade", "bloom", "comet", "halves",
];
/// The LEDs of the simulated ring.
const LEDS: u64 = 16;

/// The LED manager's state.
#[derive(Debug, Default)]
pub(crate) struct Leds {
    looks: BTreeMap<String, String>,
    /// What the API asked for, and until when.
    ask: Option<(String, Option<Instant>)>,
    /// Last custom pixels (or first frame of an animation) set via `board.ring.set`.
    custom_pixels: Option<Value>,
    /// Whether the board is playing an animated look or multi-frame timeline.
    animating: bool,
}

impl Leds {
    /// Answers an `led.*` call or `board.ring.set`; `running`: a pipeline runs.
    pub(crate) fn call(
        &mut self,
        name: &str,
        args: &Value,
        running: bool,
    ) -> Result<Value, String> {
        let text = |key: &str| {
            args[key]
                .as_str()
                .ok_or_else(|| format!("{name} needs `{key}`"))
        };
        if self
            .ask
            .as_ref()
            .is_some_and(|(_, until)| until.is_some_and(|at| at <= Instant::now()))
        {
            self.ask = None;
        }
        match name {
            "led.states" => Ok(SHIPPED.iter().map(|(state, _)| self.state(state)).collect()),
            "led.state.set" => {
                let (state, look) = (known(text("name")?)?, text("look")?);
                if !look
                    .split_whitespace()
                    .next()
                    .is_some_and(|shape| SHAPES.contains(&shape))
                {
                    return Err("the pattern kind is not off, solid, blink, chase, bar, breathe, fade, bloom, comet or halves".into());
                }
                self.looks.insert(state.to_owned(), look.to_owned());
                Ok(self.state(state))
            }
            "led.state.restore" => {
                let state = known(text("name")?)?;
                self.looks.remove(state);
                Ok(self.state(state))
            }
            "led.request" => {
                let state = known(text("state")?)?;
                self.ask = Some((state.to_owned(), until(args)));
                Ok(json!({ "showing": true, "because": Value::Null }))
            }
            "board.ring.set" => {
                let (count, animating, preview_px) = if let Some(pixels) = args["pixels"].as_array()
                {
                    (pixels.len(), false, Some(Value::Array(pixels.clone())))
                } else if let Some(frames) = args["frames"].as_array() {
                    if frames.is_empty() {
                        return Err("board.ring.set `frames` must be non-empty".into());
                    }
                    let first_px = frames[0]["pixels"].as_array().cloned();
                    let count = first_px.as_ref().map_or(LEDS as usize, Vec::len);
                    (count, frames.len() > 1, first_px.map(Value::Array))
                } else if let Some(look) = args["look"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let shape = look.split_whitespace().next().unwrap_or("");
                    if !SHAPES.contains(&shape) {
                        return Err("the pattern kind is not off, solid, blink, chase, bar, breathe, fade, bloom, comet or halves".into());
                    }
                    let moving = !matches!(shape, "off" | "solid");
                    (LEDS as usize, moving, None)
                } else {
                    return Err("board.ring.set needs `pixels`, `frames`, or `look`".into());
                };
                self.ask = Some(("custom".to_owned(), until(args)));
                self.custom_pixels = preview_px;
                self.animating = animating;
                Ok(
                    json!({ "ok": true, "resource": "lemnos.device.ring", "count": count, "animating": animating }),
                )
            }
            "led.release" => {
                self.custom_pixels = None;
                self.animating = false;
                Ok(json!({ "released": self.ask.take().is_some() }))
            }
            "led.status" => {
                let own = if running { "looking" } else { "idle" };
                let ask = |state: &str, source, class| json!({ "state": state, "source": source, "class": class });
                let mut status = match &self.ask {
                    Some((state, _)) => ask(state, "the API", "api"),
                    None => ask(own, "the board", "board"),
                };
                status["waiting"] = match &self.ask {
                    Some(_) => json!([ask(own, "the board", "board")]),
                    None => json!([]),
                };
                status["covered"] = Value::Null;
                status["leds"] = json!(LEDS);
                status["ceiling"] = Value::Null;
                let active_state = status["state"].as_str().unwrap_or(own).to_owned();
                status["animating"] = json!(if active_state == "custom" {
                    self.animating
                } else {
                    !matches!(active_state.as_str(), "off" | "target" | "illuminate")
                });
                if active_state == "custom"
                    && let Some(ref px) = self.custom_pixels
                {
                    status["pixels"] = px.clone();
                }
                Ok(status)
            }
            _ => Err(format!("unknown LED call `{name}`")),
        }
    }

    fn state(&self, name: &str) -> Value {
        let shipped = SHIPPED
            .iter()
            .find(|(state, _)| *state == name)
            .map_or("", |(_, look)| look);
        let look = self.looks.get(name).map_or(shipped, String::as_str);
        json!({ "name": name, "look": look, "shipped": shipped, "default": look == shipped })
    }
}

fn known(name: &str) -> Result<&'static str, String> {
    SHIPPED
        .iter()
        .find(|(state, _)| *state == name)
        .map(|(state, _)| *state)
        .ok_or_else(|| format!("there is no LED state `{name}`"))
}

fn until(args: &Value) -> Option<Instant> {
    match args["hold_s"].as_u64().unwrap_or(60) {
        0 => None,
        seconds => Some(Instant::now() + Duration::from_secs(seconds)),
    }
}
