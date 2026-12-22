use crate::board_layout::{ACCEPT, BACK, HOME, NEXT, PREVIOUS};

pub struct Parameter {
    pub name: &'static str,
    pub minimum: i16,
    pub maximum: i16,
    pub initial: i16,
}

pub const PARAMETERS: [Parameter; 3] = [
    Parameter {
        name: "MIDI CH",
        minimum: 1,
        maximum: 16,
        initial: 1,
    },
    Parameter {
        name: "OCTAVE",
        minimum: -3,
        maximum: 3,
        initial: 0,
    },
    Parameter {
        name: "TEMPO",
        minimum: 30,
        maximum: 300,
        initial: 120,
    },
];

pub struct Menu {
    pub selected: usize,
    pub values: [i16; PARAMETERS.len()],
    draft: Option<i16>,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            selected: 0,
            values: PARAMETERS.map(|parameter| parameter.initial),
            draft: None,
        }
    }
}

impl Menu {
    pub fn is_editing(&self) -> bool {
        self.draft.is_some()
    }

    pub fn draft(&self) -> Option<i16> {
        self.draft
    }

    pub fn navigate(&mut self, buttons: u32, detents: i32) {
        let change = detents + i32::from(buttons & NEXT != 0) - i32::from(buttons & PREVIOUS != 0);
        if buttons & HOME != 0 {
            self.draft = None;
            self.selected = 0;
        } else if buttons & BACK != 0 {
            if self.draft.take().is_none() {
                self.selected = 0;
            }
        } else if let Some(value) = self.draft {
            let parameter = &PARAMETERS[self.selected];
            let updated = (i32::from(value) + change)
                .clamp(i32::from(parameter.minimum), i32::from(parameter.maximum))
                as i16;
            if buttons & ACCEPT != 0 {
                self.values[self.selected] = updated;
                self.draft = None;
            } else {
                self.draft = Some(updated);
            }
        } else {
            self.selected =
                (self.selected as i32 + change).rem_euclid(PARAMETERS.len() as i32) as usize;
            if buttons & ACCEPT != 0 {
                self.draft = Some(self.values[self.selected]);
            }
        }
    }
}
