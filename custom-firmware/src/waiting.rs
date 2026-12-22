//! One-bit signal-path monogram based on RackForge's rackforge-mark-foreground.svg.
use crate::lcd::Lcd;

pub fn render() -> Lcd {
    let mut lcd = Lcd::new();
    for y in 0..32 {
        for x in 0..72 {
            if ink(x, y) {
                lcd.invert(28 + x as usize, 3 + y as usize, 1, 1);
            }
        }
    }
    for (index, letter) in b"RACKFORGE".iter().enumerate() {
        lcd.text(30 + index * 8, 38, &[*letter], 1);
    }
    lcd.invert(12, 49, 104, 1);
    lcd.text(7, 54, b"AWAITING CONNECTION", 1);
    lcd
}

fn ink(x: i32, y: i32) -> bool {
    let between = |left, right, top, bottom| x >= left && x <= right && y >= top && y <= bottom;
    let input = (x - 3) * (x - 3) + (y - 15) * (y - 15);
    let junction = (x - 50) * (x - 50) + (y - 15) * (y - 15);
    if input <= 1 || junction <= 1 {
        return false;
    }
    input <= 9
        || junction <= 9
        || between(3, 32, 14, 16)
        || between(9, 32, 1, 3)
        || between(9, 11, 3, 10)
        || between(34, 36, 5, 12)
        || between(32, 35, 2, 4)
        || between(32, 35, 12, 15)
        || ((16..=30).contains(&y) && (10 * x - 9 * y - 119).abs() <= 18)
        || between(39, 47, 28, 30)
        || between(47, 50, 26, 29)
        || between(49, 51, 5, 26)
        || between(50, 53, 2, 5)
        || between(53, 67, 1, 3)
        || between(50, 67, 14, 16)
        || ((67..=71).contains(&x) && (y - 15).abs() <= 71 - x)
}
