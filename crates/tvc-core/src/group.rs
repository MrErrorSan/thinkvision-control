//! One slider for several displays. It moves them all and keeps the difference between them, because equal
//! percentages don't look equally bright on different panels.

use std::collections::BTreeMap;

/// The shared slider's position and each display's offset from it, in percent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    position: i32,
    offsets: BTreeMap<String, i32>,
}

impl Group {
    /// The group for the displays' current percentages. `previous` is kept while it still explains them, so the
    /// differences survive a trip to 0 or 100.
    pub fn new(current: &BTreeMap<String, i32>, previous: Option<&Group>) -> Self {
        if let Some(p) = previous.filter(|p| p.targets(p.position) == *current) {
            return p.clone();
        }
        let n = current.len().max(1) as i32;
        let position = (current.values().sum::<i32>() + n / 2) / n;
        Self { position, offsets: current.iter().map(|(id, v)| (id.clone(), v - position)).collect() }
    }

    pub fn position(&self) -> i32 {
        self.position
    }

    /// Moves the slider and returns every display's new percentage.
    pub fn move_to(&mut self, position: i32) -> BTreeMap<String, i32> {
        self.position = position.clamp(0, 100);
        self.targets(self.position)
    }

    fn targets(&self, position: i32) -> BTreeMap<String, i32> {
        self.offsets.iter().map(|(id, o)| (id.clone(), (position + o).clamp(0, 100))).collect()
    }
}
