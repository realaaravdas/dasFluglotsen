//! Gamepad layout, independent of the input backend. The desktop app reads the first connected pad (gilrs on Windows
//! and macOS) into a `PadState` every frame; `map` turns it into movement, look and edge-triggered commands.
//!
//! | Control | Action |
//! |---|---|
//! | left stick | move (walk / drone / buggy) |
//! | right stick | look; moves an on-screen pointer while a menu or the computer is open |
//! | A | click what the crosshair / pointer is on (uses the object when no panel is under it) |
//! | B | back (same as Esc) |
//! | Y | ATC computer |
//! | X | ask a colleague to cover / return |
//! | LB (hold) or left stick click | walk briskly / drone boost |
//! | RT / LT | drone up / down (RT also brakes the buggy, LT crouches) |
//! | RB | stop tracking an aircraft |
//! | View / Select | camera drone |
//! | Menu / Start | pause menu |
//! | D-pad up / right / down / left | menu entries 1 / 2 / 3 / 4 |

pub mod btn {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LB: u32 = 1 << 4;
    pub const RB: u32 = 1 << 5;
    pub const START: u32 = 1 << 6;
    pub const SELECT: u32 = 1 << 7;
    pub const LSTICK: u32 = 1 << 8;
    pub const RSTICK: u32 = 1 << 9;
    pub const UP: u32 = 1 << 10;
    pub const DOWN: u32 = 1 << 11;
    pub const LEFT: u32 = 1 << 12;
    pub const RIGHT: u32 = 1 << 13;
}

/// Raw pad reading: sticks -1..1 (y up), triggers 0..1, `buttons` = `btn::*` bits held.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadState {
    pub connected: bool,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
    pub buttons: u32,
}

/// A command triggered on the frame a button goes down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadCmd {
    Click,
    Back,
    Computer,
    Cover,
    StopTracking,
    Drone,
    Pause,
    Menu(u8),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadOut {
    pub fwd: f32,
    pub right: f32,
    /// degrees to turn this frame
    pub yaw: f32,
    pub pitch: f32,
    /// pointer movement in points this frame (menus / computer)
    pub cursor: [f32; 2],
    pub sprint: bool,
    pub up: bool,
    pub down: bool,
    pub cmds: Vec<PadCmd>,
}

/// Radial dead zone with the remaining range rescaled to 0..1, so small stick drift does nothing.
pub fn deadzone(x: f32, y: f32, dz: f32) -> (f32, f32) {
    let m = (x * x + y * y).sqrt();
    if m <= dz || m <= 1e-6 {
        return (0.0, 0.0);
    }
    let k = ((m - dz) / (1.0 - dz)).min(1.0) / m;
    (x * k, y * k)
}

/// Look speed at full deflection, degrees per second (times the mouse-sensitivity setting).
pub const LOOK_YAW_DPS: f32 = 150.0;
pub const LOOK_PITCH_DPS: f32 = 105.0;
/// Pointer speed at full deflection, points per second.
pub const CURSOR_PPS: f32 = 900.0;

pub fn map(p: &PadState, prev_buttons: u32, dt: f32, sens: f32, invert_y: bool) -> PadOut {
    if !p.connected {
        return PadOut::default();
    }
    let (lx, ly) = deadzone(p.lx, p.ly, 0.18);
    let (rx, ry) = deadzone(p.rx, p.ry, 0.16);
    // a gentle response curve: precise aiming near the centre, fast turns at full tilt
    let curve = |v: f32| v.signum() * v.abs().powf(1.6);
    let inv = if invert_y { -1.0 } else { 1.0 };
    let down = |b: u32| p.buttons & b != 0;
    let pressed = |b: u32| p.buttons & b != 0 && prev_buttons & b == 0;
    let mut cmds = Vec::new();
    for (b, c) in [
        (btn::A, PadCmd::Click),
        (btn::B, PadCmd::Back),
        (btn::Y, PadCmd::Computer),
        (btn::X, PadCmd::Cover),
        (btn::RB, PadCmd::StopTracking),
        (btn::SELECT, PadCmd::Drone),
        (btn::START, PadCmd::Pause),
        (btn::UP, PadCmd::Menu(1)),
        (btn::RIGHT, PadCmd::Menu(2)),
        (btn::DOWN, PadCmd::Menu(3)),
        (btn::LEFT, PadCmd::Menu(4)),
    ] {
        if pressed(b) {
            cmds.push(c);
        }
    }
    PadOut {
        fwd: ly,
        right: lx,
        yaw: curve(rx) * LOOK_YAW_DPS * sens * dt,
        pitch: curve(ry) * LOOK_PITCH_DPS * sens * dt * inv,
        cursor: [curve(rx) * CURSOR_PPS * dt, -curve(ry) * CURSOR_PPS * dt],
        sprint: down(btn::LB) || down(btn::LSTICK),
        up: p.rt > 0.35,
        down: p.lt > 0.35,
        cmds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dead_zone_and_edges() {
        assert_eq!(deadzone(0.1, 0.1, 0.18), (0.0, 0.0));
        let (x, _) = deadzone(1.0, 0.0, 0.18);
        assert!((x - 1.0).abs() < 1e-5);

        let mut p = PadState { connected: true, ly: 1.0, buttons: btn::A | btn::LB, ..Default::default() };
        let o = map(&p, 0, 1.0 / 60.0, 1.0, false);
        assert!((o.fwd - 1.0).abs() < 1e-5);
        assert!(o.sprint);
        assert_eq!(o.cmds, vec![PadCmd::Click]);
        // held, not newly pressed: no repeat
        let o2 = map(&p, p.buttons, 1.0 / 60.0, 1.0, false);
        assert!(o2.cmds.is_empty());
        // full right stick for one second turns LOOK_YAW_DPS degrees
        p.rx = 1.0;
        let o3 = map(&p, p.buttons, 1.0, 1.0, false);
        assert!((o3.yaw - LOOK_YAW_DPS).abs() < 0.5);
        // a disconnected pad does nothing
        p.connected = false;
        assert_eq!(map(&p, 0, 1.0, 1.0, false), PadOut::default());
    }
}
