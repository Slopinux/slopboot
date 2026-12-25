//! The boot menu. Firmware text remains usable on a serial-only machine.

use crate::efi::{Firmware, Screen, Status, ABORTED, NOT_READY};

pub struct Choice {
    pub graphical: bool,
    pub verbose: bool,
}

const GRAY: u64 = 7;
const GREEN: u64 = 10;

fn logo(screen: Screen) -> Result<(), Status> {
    const ROWS: [u16; 16] = [
        0x0180, 0x03c0, 0x07e0, 0x0ff0, 0x1ff8, 0x3ffc, 0x7ffe, 0x7ffe, //
        0xe7e7, 0xe7e7, 0xffff, 0xf81f, 0x7c3e, 0x7ffe, 0x3ffc, 0x0ff0,
    ];
    if screen.width < 640 || screen.height < 400 {
        return Ok(());
    }
    let scale = (screen.height / 96).min(screen.width / 64);
    let left = (screen.width - 16 * scale) / 2;
    let top = screen.height / 2;
    for (y, row) in (0..).zip(ROWS) {
        for x in 0..16 {
            if row & (0x8000 >> x) != 0 {
                screen.fill(0x75ee76, left + x * scale, top + y * scale, scale, scale)?;
            }
        }
    }
    Ok(())
}

/// Show the menu and wait for a key or the timeout. Esc is `ABORTED`.
pub fn menu(firmware: Firmware, title: &str, live: bool) -> Result<Choice, Status> {
    let out = firmware.console;
    out.color(GRAY);
    out.clear();
    out.color(GREEN);
    out.print("\r\n    SlopBoot  /  ");
    out.print(title);
    out.color(GRAY);
    if live {
        out.print("\r\n\r\n    [G] Graphical desktop with terminal\r\n");
        out.color(GREEN);
        out.print("    [T] Text console (default)\r\n");
        out.color(GRAY);
        out.print("\r\n    [Enter] Text    [V] Verbose text    [Esc] Return to firmware\r\n");
    } else {
        out.print("\r\n\r\n    [Enter] Boot now    [V] Verbose    [Esc] Return to firmware\r\n");
    }
    if let Some(screen) = Screen::new(firmware.boot) {
        // The logo is decoration: boot without it if drawing fails.
        let _ = logo(screen);
    }
    out.print(if live {
        "\r\n    Starting automatically in 8 seconds...\r\n"
    } else {
        "\r\n    Starting automatically in 2 seconds...\r\n"
    });

    let mut choice = Choice {
        graphical: false,
        verbose: false,
    };
    for _ in 0..if live { 160 } else { 40 } {
        match firmware.keyboard.key() {
            Ok(key) => match (key.scan, u8::try_from(key.character).unwrap_or(0)) {
                (23, _) | (_, 27) => return Err(ABORTED),
                (_, b'v' | b'V') => {
                    choice.verbose = true;
                    break;
                }
                (_, b'g' | b'G') if live => {
                    choice.graphical = true;
                    break;
                }
                (_, b't' | b'T') if live => break,
                (_, b'\r') => break,
                _ => {}
            },
            Err(NOT_READY) => {}
            Err(_) => break,
        }
        if firmware.boot.stall(50_000).is_err() {
            break;
        }
    }
    if live {
        out.print(if choice.graphical {
            "    Graphical desktop\r\n"
        } else {
            "    Text console\r\n"
        });
    }
    out.print(if choice.verbose {
        "    Loading Linux (verbose)...\r\n"
    } else {
        "    Loading Linux...\r\n"
    });
    Ok(choice)
}
