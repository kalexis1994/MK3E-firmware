#![no_std]
#![no_main]

mod board;
mod board_layout;
use board_layout::geometry;
mod font;
mod gestures;
mod lcd;
mod mailbox;
mod menu;
mod screen;
mod terminal;
mod waiting;

use board_layout::*;
use terminal::Terminal;

#[unsafe(no_mangle)]
pub extern "C" fn reset() -> ! {
    let mut menu = menu::Menu::default();
    let mut terminal = Terminal::new();
    let mut local = false;
    let mut previous = 0;
    let mut packet = [0; MAX_PACKET];
    let waiting = waiting::render();
    let show_waiting = || board::present(&waiting, [[0; 3]; 4]);
    show_waiting();
    loop {
        let mode = if local {
            STANDALONE
        } else if terminal.active() {
            LINKED
        } else {
            WAITING
        };
        match mailbox::wait(mode) {
            PANEL => {
                let (buttons, detents, now) = mailbox::panel();
                let pressed = buttons & !previous;
                previous = buttons;
                if terminal.active() {
                    terminal.gestures.scan(buttons, detents, now);
                    continue;
                }
                if pressed & LOCAL != 0 {
                    local = !local;
                    terminal = Terminal::new();
                    if !local {
                        show_waiting();
                    }
                }
                if local {
                    let mut display = lcd::Lcd::new();
                    let keys = if pressed & PUSH != 0 {
                        pressed | ACCEPT
                    } else {
                        pressed
                    };
                    menu.navigate(keys, detents);
                    screen::render(&mut display, &menu);
                    board::local(&display, menu.is_editing());
                }
            }
            RECEIVE => {
                let was_active = terminal.active();
                if local
                    || terminal
                        .exchange(mailbox::receive(&mut packet), board::pages, mailbox::send)
                        .is_none()
                {
                    mailbox::send(255, &[]);
                    terminal = Terminal::new();
                    if !local {
                        show_waiting();
                    }
                } else if !was_active && terminal.active() {
                    terminal.gestures.suppress_held(previous);
                }
            }
            DETACH => {
                terminal = Terminal::new();
                if !local {
                    show_waiting();
                }
            }
            _ => {}
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}
