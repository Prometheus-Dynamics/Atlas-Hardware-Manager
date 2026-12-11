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
                let count = args["pixels"]
                    .as_array()
                    .map(Vec::len)
                    .ok_or("board.ring.set needs `pixels`")?;
                self.ask = Some(("custom".to_owned(), until(args)));
                Ok(json!({ "ok": true, "resource": "lemnos.device.ring", "count": count }))
            }
            "led.release" => Ok(json!({ "released": self.ask.take().is_some() })),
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
