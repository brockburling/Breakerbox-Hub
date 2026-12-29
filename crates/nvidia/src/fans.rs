//! A graphics card's own fans, through NVAPI: how fast each turns, and
//! setting a speed by hand or handing them back to the card. NVIDIA's
//! public header lists none of this; that the three calls exist, their
//! numbers and the layout of what they pass are known from the open
//! project LibreHardwareMonitor (MPL-2.0), which reads and sets cards'
//! fans the same way. Nothing here is copied from it: the layouts are
//! written out again below. A driver update could take the calls away:
//! then the fans are simply left to the card.

/// The calls' numbers, for NVAPI's own way in.
pub const GET_STATUS: u32 = 0x35AE_D5E8;
pub const GET_CONTROL: u32 = 0x814B_209F;
pub const SET_CONTROL: u32 = 0xA589_71A5;

const MOST: usize = 32;

/// One fan as the card reports it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusItem {
    pub id: u32,
    pub rpm: u32,
    pub lowest: u32,
    pub highest: u32,
    pub level: u32,
    reserved: [u32; 8],
}

/// Every fan's state: what `GET_STATUS` fills in.
#[repr(C)]
#[derive(Debug)]
pub struct Status {
    version: u32,
    pub count: u32,
    reserved: [u64; 4],
    pub items: [StatusItem; MOST],
}

/// Who decides one fan's speed, and the speed when it is set by hand.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ControlItem {
    pub id: u32,
    pub level: u32,
    /// 0: the card decides. 1: the level above is kept.
    pub mode: u32,
    reserved: [u32; 8],
}

/// What `GET_CONTROL` fills in and `SET_CONTROL` takes.
#[repr(C)]
#[derive(Debug)]
pub struct Control {
    version: u32,
    reserved: u32,
    pub count: u32,
    reserved_more: [u32; 8],
    pub items: [ControlItem; MOST],
}

/// NVAPI's version number for a structure: its size, and which layout.
const fn version(size: usize, layout: u32) -> u32 {
    size as u32 | (layout << 16)
}

impl Status {
    pub fn new() -> Status {
        Status { version: version(std::mem::size_of::<Status>(), 1), count: 0, reserved: [0; 4], items: [StatusItem::default(); MOST] }
    }
}

impl Default for Status {
    fn default() -> Self {
        Status::new()
    }
}

impl Control {
    pub fn new() -> Control {
        Control { version: version(std::mem::size_of::<Control>(), 1), reserved: 0, count: 0, reserved_more: [0; 8], items: [ControlItem::default(); MOST] }
    }

    /// Every fan to one speed by hand (never over 100), or with `None`
    /// back to the card's own judgment. Nothing else is touched.
    pub fn decide(&mut self, percent: Option<u8>) {
        let count = (self.count as usize).min(MOST);
        for item in &mut self.items[..count] {
            match percent {
                Some(percent) => (item.level, item.mode) = (u32::from(percent.min(100)), 1),
                None => item.mode = 0,
            }
        }
    }
}

impl Default for Control {
    fn default() -> Self {
        Control::new()
    }
}

/// Hotter than this the fans are held at full speed, whatever the curve says.
pub const TOO_HOT: f32 = 85.0;

/// The speed to hold the card's fans at, in percent, or `None` for the
/// card to decide: with no reading, with too few points, and whenever
/// the curve asks for less than
/// the card allows by hand (`lowest`), which is also what lets the fans
/// stop when it is cool. `points` are (degrees, percent), in any order.
/// A change of under three percent from `held` isn't made, so the fans
/// don't hunt.
pub fn decide(points: &[(f32, u8)], celsius: Option<f32>, lowest: u8, held: Option<u8>) -> Option<u8> {
    let celsius = celsius.filter(|celsius| celsius.is_finite())?;
    if celsius >= TOO_HOT {
        return Some(100);
    }
    let mut points: Vec<(f32, u8)> = points.iter().copied().filter(|point| point.0.is_finite()).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (*points.first()?, *points.last()?);
    if points.len() < 2 {
        return None;
    }
    let wanted = if celsius <= first.0 {
        f32::from(first.1)
    } else if celsius >= last.0 {
        f32::from(last.1)
    } else {
        let at = points.windows(2).find(|pair| celsius <= pair[1].0)?;
        let along = (celsius - at[0].0) / (at[1].0 - at[0].0).max(0.001);
        f32::from(at[0].1) + (f32::from(at[1].1) - f32::from(at[0].1)) * along
    };
    let wanted = wanted.round().clamp(0.0, 100.0) as u8;
    if wanted < lowest {
        return None;
    }
    match held {
        Some(held) if wanted.abs_diff(held) < 3 => Some(held),
        _ => Some(wanted),
    }
}

/// One of the card's fans, in plain terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fan {
    pub id: u32,
    pub rpm: u32,
    /// Percent now, and the least and most the card allows.
    pub percent: u8,
    pub lowest: u8,
    pub highest: u8,
    /// Whether its speed is set by hand (by some program) right now.
    pub by_hand: bool,
}

/// The two answers read together.
pub fn read(status: &Status, control: &Control) -> Vec<Fan> {
    status.items[..(status.count as usize).min(MOST)]
        .iter()
        .map(|item| Fan {
            id: item.id,
            rpm: item.rpm,
            percent: item.level.min(100) as u8,
            lowest: item.lowest.min(100) as u8,
            highest: item.highest.min(100) as u8,
            by_hand: control.items[..(control.count as usize).min(MOST)].iter().any(|set| set.id == item.id && set.mode == 1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layouts_are_the_sizes_nvapi_expects_and_say_so() {
        assert_eq!((std::mem::size_of::<StatusItem>(), std::mem::size_of::<Status>()), (52, 1704));
        assert_eq!((std::mem::size_of::<ControlItem>(), std::mem::size_of::<Control>()), (44, 1452));
        assert_eq!((Status::new().version, Control::new().version), (1704 | 1 << 16, 1452 | 1 << 16));
    }

    #[test]
    fn the_speed_follows_the_curve_and_the_card_decides_whenever_in_doubt() {
        let curve = [(40.0, 0), (60.0, 40), (80.0, 100)];
        assert_eq!(decide(&curve, Some(70.0), 30, None), Some(70));
        assert_eq!(decide(&curve, Some(60.0), 30, None), Some(40));
        assert_eq!(decide(&curve, Some(50.0), 30, None), None, "20 % is under what the card allows by hand: the card decides, and may stop them");
        assert_eq!(decide(&curve, Some(30.0), 30, Some(40)), None);
        assert_eq!(decide(&curve, Some(84.0), 30, None), Some(100));
        assert_eq!(decide(&[(40.0, 30), (90.0, 50)], Some(85.0), 30, Some(48)), Some(100), "too hot: full speed, whatever the curve says");
        assert_eq!(decide(&curve, None, 30, Some(50)), None, "no reading");
        assert_eq!(decide(&[(50.0, 60)], Some(55.0), 30, None), None, "one point is no curve");
        // Small changes aren't made.
        assert_eq!(decide(&curve, Some(70.5), 30, Some(70)), Some(70));
        assert_eq!(decide(&curve, Some(72.0), 30, Some(70)), Some(76));
        // Points in any order.
        assert_eq!(decide(&[(80.0, 100), (40.0, 0), (60.0, 40)], Some(70.0), 30, None), Some(70));
    }

    #[test]
    fn deciding_changes_only_the_fans_the_card_listed() {
        let mut control = Control::new();
        control.count = 2;
        (control.items[0].id, control.items[1].id, control.items[1].level) = (1, 2, 33);
        control.decide(Some(140));
        assert_eq!((control.items[0].level, control.items[0].mode, control.items[1].level, control.items[2].mode), (100, 1, 100, 0));
        control.decide(None);
        assert_eq!((control.items[0].mode, control.items[1].mode, control.items[1].level), (0, 0, 100), "handed back, the level is left as it was");
        let mut status = Status::new();
        status.count = 1;
        (status.items[0].id, status.items[0].rpm, status.items[0].level, status.items[0].lowest, status.items[0].highest) = (2, 1200, 45, 30, 100);
        control.decide(Some(45));
        assert_eq!(read(&status, &control), [Fan { id: 2, rpm: 1200, percent: 45, lowest: 30, highest: 100, by_hand: true }]);
    }
}
