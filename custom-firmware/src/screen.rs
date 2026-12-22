use crate::{
    lcd::Lcd,
    menu::{Menu, PARAMETERS},
};

pub fn render(display: &mut Lcd, menu: &Menu) {
    if let Some(value) = menu.draft() {
        editor(display, menu.selected, value);
        footer(display, ["BACK", "-", "+", "SAVE"]);
    } else {
        overview(display, menu);
        footer(display, ["HOME", "PREV", "NEXT", "EDIT"]);
    }
}

fn overview(display: &mut Lcd, menu: &Menu) {
    for (index, height) in [4, 9, 6, 3].into_iter().enumerate() {
        display.invert(3 + index * 3, 10 - height, 2, height);
    }
    display.text(19, 2, b"RACKFORGE", 1);
    display.text(108, 2, &[b'1' + menu.selected as u8, b'/', b'3'], 1);
    display.invert(0, 12, 128, 1);
    for (index, parameter) in PARAMETERS.iter().enumerate() {
        let y = 15 + index * 12;
        if index == menu.selected {
            display.invert(0, y, 128, 11);
            display.text(3, y + 2, b">", 1);
        }
        display.text(14, y + 2, parameter.name.as_bytes(), 1);
        let digits = number(menu.values[index]);
        display.text(100, y + 2, &digits, 1);
    }
}

fn editor(display: &mut Lcd, selected: usize, value: i16) {
    let parameter = &PARAMETERS[selected];
    display.invert(0, 0, 128, 12);
    display.text(4, 2, parameter.name.as_bytes(), 1);
    display.text(101, 2, b"EDIT", 1);
    let digits = number(value);
    let first = digits.iter().position(|&digit| digit != b' ').unwrap_or(3);
    display.text(65 - (4 - first) * 9, 17, &digits[first..], 3);
    let filled = (value - parameter.minimum) as usize * 114
        / (parameter.maximum - parameter.minimum) as usize;
    display.invert(5, 43, 118, 6);
    display.invert(6, 44, 116, 4);
    display.invert(7, 45, filled, 2);
}

fn footer(display: &mut Lcd, labels: [&str; 4]) {
    display.invert(0, 52, 128, 1);
    for (index, label) in labels.iter().enumerate() {
        let x = index * 32;
        if index > 0 {
            display.invert(x, 55, 1, 7);
        }
        display.text(x + 17 - label.len() * 3, 55, label.as_bytes(), 1);
    }
}

fn number(value: i16) -> [u8; 4] {
    let mut digits = [b' '; 4];
    let mut magnitude = value.unsigned_abs();
    let mut index = 3;
    loop {
        digits[index] = b'0' + (magnitude % 10) as u8;
        magnitude /= 10;
        if magnitude == 0 {
            break;
        }
        index -= 1;
    }
    if value < 0 {
        digits[index - 1] = b'-';
    }
    digits
}
