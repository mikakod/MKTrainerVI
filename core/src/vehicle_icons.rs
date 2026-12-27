//! Original illustrations in a 640 x 320 viewport. The class chooses a family
//! and the ID picks proportions and trim. No model data, files or scene access.
type Point = (i32, i32);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Icon {
    Super,
    Sport,
    Coupe,
    Classic,
    Muscle,
    Sedan,
    Hatch,
    Suv,
    Offroad,
    Pickup,
    Van,
    Patrol,
    Medic,
    Armored,
    Truck,
    Bus,
    Train,
    Trailer,
    Tractor,
    Cart,
    Motorbike,
    Cycle,
    Boat,
    Sail,
    Ski,
    Plane,
    Jet,
    Helicopter,
    Tank,
}
use Icon::*;

pub(super) fn group(class: &str) -> Option<Icon> {
    Some(match class {
        "Supercars" | "Super" => Super,
        "Sports" => Sport,
        "Coupe" => Coupe,
        "Classic" => Classic,
        "Muscle" => Muscle,
        "Sedans" | "Sedan" | "Other" => Sedan,
        "Compact" => Hatch,
        "SUVs" | "SUV" => Suv,
        "Off-road" => Offroad,
        "Pickup" | "Utility" => Pickup,
        "Van" | "Service" => Van,
        "Police" | "Emergency" => Patrol,
        "Medic" => Medic,
        "Military" | "Weaponized" | "Armored" => Armored,
        "Industrial" | "Commercial" => Truck,
        "Bus" => Bus,
        "Train" => Train,
        "Trailer" => Trailer,
        "Tractor" => Tractor,
        "Cart" => Cart,
        "Motorcycle" | "Motorcycles" => Motorbike,
        "Bicycle" => Cycle,
        "Boats" | "Boat" => Boat,
        "Sail" => Sail,
        "Watercraft" => Ski,
        "Plane" | "Aircraft" => Plane,
        "Jet" => Jet,
        "Helicopter" => Helicopter,
        "Tank" => Tank,
        _ => return None,
    })
}

// Mix even consecutive IDs. Each piece of trim uses its own fixed bit range,
// so adding a detail doesn't reshuffle all the existing proportions.
#[derive(Clone, Copy)]
struct Style(u64);
impl Style {
    fn new(id: u64) -> Self {
        let v = (id ^ (id >> 31)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        Self(v ^ v.rotate_left(23) ^ (v >> 17))
    }
    fn pick(self, bit: u32, n: i32) -> i32 {
        (self.0.rotate_right(bit) as u16 as i32) % n
    }
    fn offset(self, bit: u32, range: i32) -> i32 {
        self.pick(bit, 2 * range + 1) - range
    }
}

struct Brush<'a> {
    paint: &'a mut dyn FnMut(usize, &[Point]),
}

impl Brush<'_> {
    fn face(&mut self, ink: usize, points: &[Point]) {
        (self.paint)(ink, points);
    }

    fn oval(&mut self, ink: usize, center: Point, w: i32, h: i32) {
        let points: [_; 32] = std::array::from_fn(|i| polar(center, w, h, i));
        self.face(ink, &points);
    }

    fn wheel(&mut self, center: Point, r: i32, s: Style, rugged: bool) {
        let (x, y) = center;
        let w = r * 4 / 5;
        let rim = if rugged { r * 59 / 100 } else { r * (72 + s.pick(21, 10)) / 100 };
        let rw = rim * 4 / 5;
        self.oval(0, (x - 6, y + 1), w, r);
        self.oval(1, center, w, r);
        self.oval(0, (x, y + 2), w - 2, r - 2);
        self.oval(4, center, rw, rim);
        self.oval(0, center, rw - 3, rim - 3);
        self.oval(1, center, rw * 2 / 3, rim * 2 / 3);
        let count = [5, 6, 8][s.pick(39, 3) as usize];
        let phase = s.pick(43, 8) as usize;
        for i in 0..count {
            let a = phase + i * 32 / count;
            let at = |j| polar(center, rw - 1, rim - 1, j);
            let hub = |j| polar(center, rw / 4, rim / 4, j);
            self.face(3, &[hub(a), at(a + 1), at(a + 3), hub(a + 4)]);
            self.face(4, &[hub(a), at(a + 1), at(a + 2), hub(a + 2)]);
        }
        self.oval(0, center, rw / 4, rim / 4);
        self.oval(5, center, rw / 8, rim / 8);
    }
}

// Unit circle samples shared by the rims, spokes, tires and round details.
fn polar(center: Point, w: i32, h: i32, i: usize) -> Point {
    const SIN: [i32; 9] = [0, 195, 383, 556, 707, 831, 924, 981, 1000];
    let sin = |a: usize| {
        let v = SIN[if a & 8 == 0 { a & 7 } else { 8 - (a & 7) }];
        if a & 16 == 0 { v } else { -v }
    };
    (center.0 + w * sin(i + 8) / 1000, center.1 + h * sin(i) / 1000)
}

pub(super) fn draw(icon: Icon, id: u64, police: bool, mut paint: impl FnMut(usize, &[Point])) {
    let b = &mut Brush { paint: &mut paint };
    let s = Style::new(id);
    match icon {
        Plane | Jet | Helicopter => aircraft(b, s, icon),
        Boat | Sail | Ski => water(b, s, icon),
        Motorbike | Cycle => bike(b, s, icon),
        Truck | Train | Trailer | Bus | Tractor | Tank => heavy(b, s, icon),
        _ => road(b, s, icon, police || icon == Patrol),
    }
}

// Front three-quarter view. Coordinates run from nose to tail, across the
// bonnet to the visible side, and up from the tire contact line.
fn road(b: &mut Brush, s: Style, icon: Icon, police: bool) {
    let variant = s.pick(0, 4);
    // Cowl, windshield top, roof end, rear deck, belt, roof, tire radius.
    let (cowl, a, end, deck, belt, height, radius) = match icon {
        Super if variant == 0 => (96, 188, 240, 368, 86, 128, 49), // wedge
        Super if variant == 1 => (116, 196, 264, 340, 90, 133, 52), // track
        Super if variant == 2 => (98, 171, 254, 353, 87, 130, 51),
        Super => (132, 201, 269, 322, 92, 138, 49),
        Sport if variant == 0 => (157, 221, 280, 318, 88, 130, 48), // roadster
        Sport => (124, 201, 269, 371, 95, 140, 50),
        Coupe => (143, 209, 296, 359, 97, 143, 48),
        Classic => (164, 213, 294, 335, 92, 147, 46),
        Muscle if variant < 2 => (159, 213, 271, 369, 97, 142, 49),
        Muscle => (147, 202, 304, 343, 103, 148, 50),
        Sedan | Patrol => (119, 177, 298, 362, 100, 152, 47),
        Hatch => (96, 161, 303, 343, 103, 159, 49),
        Suv => (112, 165, 358, 398, 117, 176, 55),
        Offroad => (122, 158, 341, 373, 124, 184, 60),
        Pickup => (130, 173, 261, 279, 116, 175, 56),
        Van | Medic => (49, 104, 363, 386, 112, 187, 49),
        Armored => (92, 152, 338, 386, 126, 179, 59),
        Cart => (80, 107, 233, 252, 81, 169, 40),
        _ => unreachable!(),
    };
    let len = match icon {
        Cart => 296,
        Hatch => 369,
        Pickup | Sedan | Muscle | Van | Medic => 438,
        _ => 417,
    } + s.offset(6, 9);
    let width = if icon == Cart { 112 } else { 151 } + s.offset(10, 7);
    let a = a + s.offset(14, 9);
    let end = end + s.offset(28, 8);
    let deck = (deck + s.offset(32, 7)).min(len - 11);
    let belt = belt + s.offset(44, 4);
    let height = height + s.offset(49, 4);
    let r = radius + s.offset(53, 3);
    let front = (if icon == Cart { 54 } else { 81 }) + s.offset(57, 6);
    let rear = len - (if icon == Cart { 55 } else { 78 }) + s.offset(1, 6);
    let sporty = matches!(icon, Super | Sport | Coupe);
    let utility = matches!(icon, Pickup | Offroad | Suv | Armored | Cart);
    let delivery = matches!(icon, Van | Medic);
    let low = if icon == Cart {
        21
    } else if utility {
        37
    } else if sporty {
        14
    } else {
        22
    };
    let nose = belt
        - if sporty {
            27
        } else if delivery {
            10
        } else {
            15
        };
    let ox = (640 - len - width) / 2;
    let oy = if height >= 170 {
        259
    } else if sporty {
        237
    } else {
        246
    };
    let p = |x: i32, y: i32, z: i32| (ox + x + y, oy + y / 4 - x * 15 / 100 - z);
    let w = width;
    let side = |x, z| p(x, w, z);
    let hood = |x, z| p(x, 0, z);
    let face = |y, z| p(0, y, z);
    let line = |x| belt + x / 27;
    let under = low - 6;

    // Contact shadow, far wheels and floor.
    b.face(0, &[hood(6, 9), hood(len - 16, 5), side(len - 8, 8), side(0, 7)]);
    b.oval(0, hood(front, r / 2), r * 4 / 5, r / 2);
    b.face(
        0,
        &[hood(0, low), side(0, low), side(len, low), side(len - 11, under), side(6, under), hood(6, under)],
    );
    b.face(
        2,
        &[
            side(0, low),
            side(0, nose),
            side(cowl, belt),
            side(len - 20, line(len)),
            side(len, belt + 4),
            side(len, low + 9),
            side(len - 24, low),
        ],
    );
    b.face(
        3,
        &[
            side(0, nose),
            side(cowl, belt),
            side(len - 20, line(len)),
            side(len, belt + 4),
            side(len, belt - 20),
            side(rear, belt - 10),
            side(front, belt - 25),
        ],
    );
    b.face(
        1,
        &[side(1, low), side(front, low + 10), side(rear, low + 27), side(len, low + 6), side(len - 22, low)],
    );
    b.face(3, &[side(front, low + 3), side(rear, low + 15), side(rear, low + 7), side(front, low)]);
    b.face(
        4,
        &[
            side(0, nose),
            side(cowl, belt),
            side(len - 22, line(len)),
            side(rear - 25, belt + 3),
            side(cowl + 8, belt - 6),
        ],
    );

    // Deck, windscreen, side glazing and roof have independent facets.
    let pad = if utility || delivery { 10 } else { 21 };
    let left = |x| p(x, pad, height);
    let right = |x| p(x, w - pad, height);
    let bottom = |x| side(x, line(x));
    b.face(3, &[hood(deck, line(deck)), hood(len - 20, line(len)), side(len - 20, line(len)), bottom(deck)]);
    b.face(4, &[hood(deck, line(deck)), left(end), right(end), bottom(deck)]);
    b.face(3, &[bottom(cowl), right(a), right(end), bottom(deck)]);
    b.face(4, &[left(a), left(end), right(end), right(a)]);
    b.face(5, &[left(a), left(end), left(a + 36), right(a + 12), right(a)]);
    b.face(0, &[hood(cowl, belt), left(a), right(a), bottom(cowl)]);
    b.face(1, &[p(cowl + 3, 5, belt + 4), left(a + 1), p(a, w * 2 / 3, height), p(cowl + 6, w / 3, belt + 7)]);
    b.face(2, &[p(cowl + 3, 12, belt + 5), left(a), p(a, pad + 25, height), p(cowl + 8, 23, belt + 6)]);
    let glass_end = if delivery || icon == Pickup { end.min(a + 79) } else { end - 7 };
    let base_end = if delivery { glass_end + 9 } else { deck - 16 };
    let glass = |x| p(x, w - pad + 2, height - 7);
    b.face(0, &[bottom(cowl + 11), glass(a + 9), glass(glass_end), bottom(base_end)]);
    b.face(1, &[glass(a + 12), glass(glass_end), bottom(base_end), bottom(base_end - 30)]);
    b.face(2, &[glass(a + 12), glass(a + 53), bottom(cowl + 43), bottom(cowl + 19)]);
    if !sporty && !matches!(icon, Pickup | Cart | Classic | Muscle) && !delivery {
        let post = (glass_end + a) / 2;
        b.face(0, &[glass(post), glass(post + 10), bottom(post - 1), bottom(post - 13)]);
        b.face(1, &[bottom(post - 10), bottom(post - 7), side(post - 9, low + 20), side(post - 11, low + 20)]);
    }
    if delivery {
        b.face(2, &[glass(glass_end + 16), glass(end - 4), bottom(deck - 7), bottom(glass_end + 18)]);
        b.face(3, &[glass(glass_end + 19), glass(end - 5), bottom(deck - 63), bottom(glass_end + 20)]);
    }
    b.face(4, &[right(a), right(end), glass(end - 2), glass(a + 6), bottom(cowl + 6), bottom(cowl)]);
    if icon == Pickup {
        b.face(
            0,
            &[
                p(deck + 7, 12, line(deck)),
                p(len - 27, 12, line(len)),
                p(len - 27, w - 9, line(len)),
                p(deck + 7, w - 9, line(deck)),
            ],
        );
        b.face(
            1,
            &[
                p(deck + 9, 21, line(deck)),
                p(len - 31, 21, line(len)),
                p(len - 31, w - 28, line(len)),
                p(deck + 9, w - 28, line(deck)),
            ],
        );
    } else if matches!(icon, Offroad | Suv) && !police {
        for y in [pad + 4, w - pad - 6] {
            b.face(
                1,
                &[
                    p(a + 17, y, height),
                    p(a + 31, y, height + 11),
                    p(end - 16, y, height + 11),
                    p(end - 4, y, height),
                    p(end - 29, y, height + 5),
                    p(a + 44, y, height + 5),
                ],
            );
        }
        b.face(3, &[glass(end - 61), glass(end - 53), bottom(deck - 59), bottom(deck - 68)]);
    } else if matches!(icon, Sedan | Hatch | Classic) && !police {
        b.face(
            2,
            &[
                p(a + 18, pad + 8, height),
                p(end - 15, pad + 8, height),
                p(end - 15, w - pad - 13, height),
                p(a + 18, w - pad - 13, height),
            ],
        );
        b.face(1, &[p(a + 19, pad + 9, height), p(end - 15, pad + 9, height), p(end - 15, w - pad - 15, height)]);
    }
    b.face(
        1,
        &[
            p(cowl + 1, w - 51, belt + 4),
            p(a, w - pad - 24, height),
            p(a, w - pad - 14, height),
            p(cowl + 3, w - 45, belt + 4),
        ],
    );
    // Visible mirror and door accents.
    b.face(
        0,
        &[
            bottom(cowl + 12),
            side(cowl - 6, belt + 17),
            side(cowl + 20, belt + 21),
            side(cowl + 25, belt + 11),
            bottom(cowl + 20),
        ],
    );
    b.face(
        4,
        &[
            side(cowl - 6, belt + 18),
            side(cowl + 16, belt + 24),
            side(cowl + 20, belt + 19),
            side(cowl, belt + 15),
        ],
    );
    b.face(1, &[side(a + 16, belt - 5), side(a + 41, belt - 5), side(a + 37, belt - 10), side(a + 14, belt - 10)]);
    if sporty {
        let v = rear - 58;
        b.face(0, &[side(v - 60, low + 24), side(v + 11, belt - 7), side(v - 4, low + 14)]);
        b.face(3, &[side(v - 89, low + 19), side(v + 11, belt - 7), side(v - 55, low + 24)]);
    }
    if police || icon == Medic {
        let x = a + 27;
        b.face(
            0,
            &[p(x, 32, height + 1), p(x, 32, height + 16), p(x, w - 26, height + 16), p(x, w - 26, height + 1)],
        );
        b.face(
            5,
            &[p(x, 35, height + 5), p(x, 35, height + 14), p(x, w / 2, height + 14), p(x, w / 2, height + 5)],
        );
        b.face(
            3,
            &[
                p(x, w / 2, height + 5),
                p(x, w / 2, height + 14),
                p(x, w - 29, height + 14),
                p(x, w - 29, height + 5),
            ],
        );
        b.face(
            5,
            &[
                side(front + 48, belt - 11),
                side(rear - 35, belt - 6),
                side(rear - 48, low + 17),
                side(front + 58, low + 12),
            ],
        );
    } else if (icon == Super && variant != 0) || (icon == Muscle && variant == 2) {
        let tail = len - 23;
        b.face(
            1,
            &[
                p(tail, w - 24, belt + 11),
                p(tail - 8, w - 24, belt + 36),
                p(tail + 3, w - 24, belt + 35),
                p(tail + 8, w - 24, belt + 8),
            ],
        );
        b.face(
            1,
            &[
                p(tail, 29, belt + 12),
                p(tail - 7, 29, belt + 35),
                p(tail + 6, 29, belt + 36),
                p(tail + 14, 29, belt + 11),
            ],
        );
        b.face(
            0,
            &[
                hood(tail - 4, belt + 33),
                side(tail - 4, belt + 33),
                side(tail + 20, belt + 37),
                side(tail + 14, belt + 28),
                hood(tail - 4, belt + 27),
            ],
        );
        b.face(
            4,
            &[
                hood(tail - 9, belt + 33),
                hood(tail + 20, belt + 37),
                side(tail + 20, belt + 37),
                side(tail - 7, belt + 33),
            ],
        );
    }

    // Chiseled hood and fascia. Keep the two lamp clusters readable at 720p.
    let crease = if sporty { 22 } else { 12 };
    let mid = w / 2;
    b.face(4, &[face(0, nose), hood(cowl, belt), bottom(cowl), side(0, nose), face(mid, nose - 5)]);
    b.face(3, &[face(0, nose), hood(cowl, belt), p(cowl, crease, belt + 1), face(38, nose + 3)]);
    b.face(3, &[bottom(cowl), p(cowl, w - crease, belt + 1), face(w - 29, nose), side(0, nose)]);
    b.face(5, &[face(crease, nose + 2), p(cowl - 12, crease, belt + 1), face(crease + 13, nose + 1)]);
    if sporty {
        for y in [25, w - 25] {
            let inward = if y < mid { 1 } else { -1 };
            b.face(
                3,
                &[
                    p(7, y, nose + 4),
                    p(cowl - 15, y + inward * 4, belt + 2),
                    p(cowl / 2, y + inward * 17, nose + 12),
                ],
            );
            b.face(
                5,
                &[
                    p(4, y, nose + 4),
                    p(cowl - 15, y + inward * 4, belt + 2),
                    p(cowl / 2, y + inward * 5, nose + 18),
                ],
            );
        }
        if variant == 1 || variant == 3 {
            b.face(
                2,
                &[
                    p(35, mid - 30, nose + 14),
                    p(cowl - 26, mid - 23, belt - 4),
                    p(cowl - 26, mid + 23, belt - 4),
                    p(35, mid + 30, nose + 14),
                ],
            );
            b.face(
                0,
                &[
                    p(35, mid - 30, nose + 14),
                    p(55, mid - 19, nose + 14),
                    p(55, mid + 20, nose + 14),
                    p(35, mid + 30, nose + 14),
                ],
            );
        }
    }
    if matches!(icon, Muscle | Armored | Offroad) {
        b.face(
            2,
            &[
                p(26, mid - 24, nose + 7),
                p(cowl - 21, mid - 16, belt + 2),
                p(cowl - 21, mid + 22, belt + 2),
                p(26, mid + 25, nose + 7),
            ],
        );
        b.face(
            0,
            &[
                p(26, mid - 24, nose + 10),
                p(26, mid + 25, nose + 10),
                p(26, mid + 20, nose + 2),
                p(26, mid - 22, nose + 2),
            ],
        );
    }
    b.face(3, &[face(0, nose), face(mid, nose - 5), face(w, nose), side(0, low), face(0, low)]);
    b.face(1, &[face(0, low + 9), face(mid, low + 13), face(w, low + 7), face(w, low), face(0, low)]);
    let chin = low + 7;
    let grill = if sporty { nose - 19 } else { nose - 8 };
    b.face(0, &[face(32, grill), face(w - 32, grill), face(w - 46, chin), face(41, chin)]);
    b.face(2, &[face(40, grill - 3), face(w - 37, grill - 3), face(w - 48, grill - 8), face(47, grill - 8)]);
    if !sporty {
        for z in (chin + 5..grill - 7).step_by(9) {
            b.face(1, &[face(46, z), face(w - 44, z), face(w - 44, z + 3), face(46, z + 3)]);
        }
        b.face(2, &[face(3, chin), face(w - 3, chin), face(w - 4, low - 2), face(3, low - 2)]);
        b.face(4, &[face(1, chin), face(w - 1, chin), face(w - 1, chin - 3), face(1, chin - 3)]);
    } else if variant == 2 {
        b.face(0, &[face(4, chin + 16), face(w - 3, chin + 16), face(w - 8, chin - 1), face(11, chin - 1)]);
    }
    for flip in [false, true] {
        let lamp = |i, z| face(if flip { w - i } else { i }, z);
        let edge = if sporty { 8 } else { 15 };
        let reach = 33 + s.pick(24, 11);
        if matches!(icon, Classic | Offroad) || (icon == Muscle && variant < 2) {
            for j in [13, 31] {
                b.oval(0, lamp(j, nose - 12), 11, 13);
                b.oval(5, lamp(j, nose - 12), 7, 8);
                b.oval(3, lamp(j, nose - 14), 4, 4);
            }
            continue;
        }
        b.face(0, &[lamp(1, nose), lamp(reach + 5, nose - 7), lamp(reach, nose - edge - 5), lamp(4, nose - edge)]);
        b.face(
            5,
            &[
                lamp(5, nose - 2),
                lamp(reach, nose - 8),
                lamp(reach - 8, nose - edge - 2),
                lamp(5, nose - edge + 2),
            ],
        );
        if sporty && variant != 2 {
            let y = if flip { w - 13 } else { 12 };
            let tip = p(30 + variant * 6, y, nose + 14);
            b.face(0, &[lamp(3, nose), tip, lamp(31, nose - 2)]);
            b.face(5, &[lamp(6, nose - 1), tip, lamp(18, nose - 3)]);
        }
        b.face(0, &[lamp(6, chin + 14), lamp(25, chin + 9), lamp(31, chin - 2), lamp(11, chin - 1)]);
    }
    b.face(5, &[side(0, nose - 1), side(28, nose + 5), side(12, nose - 4), side(0, nose - 7)]);
    b.face(5, &[side(len - 27, belt + 4), side(len, belt + 1), side(len, belt - 9), side(len - 18, belt - 7)]);
    for x in [front, rear] {
        let at = side(x, r + 1);
        b.oval(2, (at.0, at.1 - 4), r * 4 / 5 + 6, r + 5);
        b.oval(0, at, r * 4 / 5 + 5, r + 4);
        b.wheel(at, r, s, utility);
    }
}

fn bike(b: &mut Brush, s: Style, icon: Icon) {
    let motor = icon == Motorbike;
    let f = 167 + s.offset(6, 14);
    let r = 477 + s.offset(18, 19);
    let ride = if motor { 15 * s.pick(0, 3) } else { 0 };
    let h = 70 + ride + s.offset(37, 10);
    let seat = 101 + s.offset(44, 13);
    for (x, y) in [(f, 212), (r, 177)] {
        if motor {
            b.wheel((x, y), 80 + s.offset(14, 5), s, ride == 0);
        } else {
            b.oval(0, (x, y), 73, 89);
            b.oval(4, (x, y), 67, 83);
            b.oval(1, (x, y), 64, 80);
            for i in 0..8 {
                b.face(2, &[(x, y), polar((x, y), 64, 80, i * 4), polar((x, y), 64, 80, i * 4 + 1)]);
            }
        }
        b.oval(3, (x, y), 14, 16);
        b.oval(0, (x, y), 7, 9);
    }
    b.face(3, &[(f, 220), (206, h - 23), (226, h - 27), (f + 9, 218)]);
    b.face(5, &[(f + 3, 207), (214, h - 16), (219, h - 11), (f + 8, 207)]);
    b.face(4, &[(194, h), (353, seat), (347, seat + 12), (195, h + 15)]);
    b.face(3, &[(202, h), (315, 200), (r, 171), (r, 183), (304, 217), (197, h + 21)]);
    b.face(4, &[(305, 203), (351, seat - 10), (r, 172), (r, 181), (359, seat + 7), (315, 208)]);
    b.face(0, &[(196, h), (183, h - 23), (249, h - 32), (246, h - 20), (215, h - 15), (210, h)]);
    b.face(1, &[(314, seat - 10), (439, seat - 30), (459, seat - 15), (334, seat + 10)]);
    if motor {
        b.face(2, &[(218, h + 2), (354, seat + 6), (406, 145), (356, 219), (244, 231), (215, 183)]);
        b.face(0, &[(230, 153), (307, 135), (383, 156), (335, 210), (263, 212)]);
        b.oval(1, (304, 172), 33, 31);
        b.oval(2, (304, 172), 21, 19);
        b.face(4, &[(195, h), (240, h - 21), (278, h - 16), (332, seat + 5), (248, 146), (206, 124)]);
        b.face(3, &[(246, 143), (278, h - 16), (336, seat + 2), (479, seat - 36), (405, seat + 17), (365, 132)]);
        b.face(1, &[(132, 132), (160, h - 9), (194, h - 33), (213, h + 20), (175, 143)]);
        b.face(5, &[(135, 126), (190, 102), (173, 134), (148, 138)]);
        b.face(3, &[(320, 216), (487, 139), (499, 151), (366, 222)]);
        b.face(5, &[(404, 183), (488, 140), (492, 145), (430, 181)]);
    } else {
        b.oval(0, (311, 205), 21, 24);
        b.face(5, &[(309, 205), (314, 205), (329, 229), (346, 229), (346, 236), (324, 236)]);
    }
}

fn water(b: &mut Brush, s: Style, icon: Icon) {
    let nose = 46 + s.offset(8, 15);
    let stern = 573 + s.offset(29, 21);
    let top = if icon == Sail { 184 } else { 161 } + s.offset(17, 7);
    let bow = top + s.offset(51, 11);
    let cabin = 265 + s.offset(5, 28);
    let h = if icon == Ski { 91 } else { 57 + s.pick(42, 33) };
    b.face(0, &[(nose + 73, bow + 100), (stern - 13, top + 31), (stern - 27, top + 58), (188, bow + 105)]);
    b.face(2, &[(nose, bow), (stern, top - 44), (stern - 23, top + 32), (195, bow + 99), (108, bow + 75)]);
    b.face(
        3,
        &[(nose, bow), (198, bow + 38), (stern, top - 44), (stern - 15, top - 1), (191, bow + 71), (96, bow + 53)],
    );
    b.face(4, &[(nose, bow), (429, top - 63), (stern, top - 44), (191, bow + 39)]);
    b.face(1, &[(nose, bow), (255, bow - 11), (191, bow + 39), (120, bow + 85)]);
    b.face(5, &[(nose, bow), (200, bow + 32), (stern, top - 44), (193, bow + 41)]);
    b.face(0, &[(194, bow + 57), (stern - 22, top - 11), (467, top + 22)]);
    if icon == Sail {
        b.face(1, &[(cabin - 5, 20), (cabin + 4, 21), (cabin + 12, top), (cabin, top)]);
        b.face(4, &[(cabin - 8, 29), (cabin - 14, top - 12), (95, top - 22)]);
        b.face(3, &[(cabin + 13, 33), (497, top - 76), (cabin + 17, top - 30)]);
        b.face(5, &[(cabin + 13, 33), (332, top - 95), (cabin + 24, top - 34)]);
    } else {
        b.face(
            1,
            &[(cabin - 70, top - 11), (cabin + 27, h), (443, h - 16), (524, top - 28), (cabin + 79, top + 4)],
        );
        b.face(0, &[(cabin + 79, top + 4), (cabin + 124, h + 17), (452, h - 6), (510, top - 25)]);
        b.face(2, &[(cabin - 53, top - 16), (cabin + 29, h + 3), (cabin + 122, h + 21), (cabin + 77, top)]);
        b.face(4, &[(cabin + 27, h), (429, h - 16), (469, h - 9), (cabin + 122, h + 19)]);
        if icon == Boat {
            for i in 0..4 {
                b.oval(0, (310 + i * 48, top + 64 - i * 9), 10, 4);
            }
        }
    }
}

fn aircraft(b: &mut Brush, s: Style, icon: Icon) {
    let x = 186 + s.offset(5, 23);
    let y = 131 + s.offset(33, 18);
    let tail = 568 + s.offset(21, 17);
    if icon == Helicopter {
        let rotor = 237 + s.offset(52, 17);
        for dx in [0, 48] {
            b.face(
                1,
                &[
                    (119 + dx, 237),
                    (133 + dx, 251),
                    (325 + dx, 228),
                    (328 + dx, 236),
                    (130 + dx, 261),
                    (108 + dx, 247),
                ],
            );
            b.face(2, &[(162 + dx, 203), (173 + dx, 204), (184 + dx, 247), (176 + dx, 247)]);
            b.face(2, &[(284 + dx, 193), (294 + dx, 193), (316 + dx, 232), (309 + dx, 232)]);
        }
        b.face(3, &[(274, 138), (tail, 104), (tail + 17, 47), (tail + 39, 45), (tail + 21, 128), (314, 192)]);
        b.face(4, &[(tail - 67, 104), (tail + 39, 95), (tail + 41, 103), (tail - 16, 119)]);
        b.face(2, &[(rotor - 14, 57), (rotor + 13, 57), (rotor + 27, 123), (rotor - 16, 120)]);
        b.face(
            4,
            &[(75, 183), (133, y - 31), (254, 86), (344, 110), (369, 151), (309, 203), (142, 235), (76, 210)],
        );
        b.face(2, &[(75, 199), (179, 205), (369, 151), (318, 207), (145, 234), (85, 219)]);
        b.face(0, &[(81, 178), (142, y - 23), (x + 38, 116), (170, 189), (94, 198)]);
        b.face(2, &[(83, 176), (142, y - 23), (x, 111), (118, 169)]);
        b.face(1, &[(188, 185), (x + 49, 117), (286, 120), (319, 157)]);
        b.face(5, &[(124, 212), (263, 184), (167, 211)]);
        b.face(3, &[(rotor - 217, 75), (rotor + 237, 39), (rotor + 227, 52), (rotor - 169, 85)]);
        b.face(4, &[(rotor - 90, 26), (rotor - 47, 26), (rotor + 119, 82), (rotor + 74, 85)]);
        b.face(1, &[(tail - 33, 62), (tail - 23, 60), (tail + 47, 151), (tail + 41, 156)]);
        b.oval(5, (tail + 7, 111), 9, 9);
        return;
    }
    let wing = if icon == Jet { 477 } else { 391 } + s.offset(14, 22);
    b.face(3, &[(201, 143), (99, 56), (132, 49), (396, 129)]);
    b.face(3, &[(424, y - 15), (tail, 29), (tail + 18, 26), (tail - 14, y + 3)]);
    b.face(2, &[(365, 127), (437, 68), (493, 65), (507, 113)]);
    b.face(
        4,
        &[
            (48, 203),
            (112, 155),
            (x, 132),
            (tail - 37, y - 39),
            (tail + 3, y - 17),
            (226, 210),
            (84, 229),
            (49, 219),
        ],
    );
    b.face(2, &[(48, 213), (115, 208), (tail + 3, y - 17), (400, 169), (212, 216), (84, 229)]);
    b.face(0, &[(97, 166), (131, 145), (x + 1, 137), (x + 8, 154), (137, 174)]);
    b.face(5, &[(121, 151), (139, 151), (145, 174), (138, 174)]);
    b.face(1, &[(190, 191), (312, 167), (wing + 57, 272), (wing + 6, 287), (205, 214)]);
    b.face(4, &[(176, 179), (324, 155), (wing + 70, 267), (wing + 8, 280)]);
    b.face(3, &[(176, 179), (324, 155), (wing + 8, 280)]);
    b.face(4, &[(452, y - 17), (539, y - 31), (617, y + 12), (592, y + 17)]);
    if icon == Plane {
        for i in 0..7 {
            b.oval(1, (233 + 21 * i, 149 - i * 4), 6, 6);
        }
        b.oval(3, (318, 238), 39, 25);
        b.oval(0, (296, 243), 22, 21);
        b.oval(2, (297, 243), 9, 9);
    }
}

fn heavy(b: &mut Brush, s: Style, icon: Icon) {
    let y = 55 + s.offset(6, 9);
    let front = 201 + s.offset(11, 12);
    let back = 521 + s.offset(24, 21);
    let roof = 32 + s.offset(34, 11);
    let w = 137 + s.offset(46, 11);
    let x = 56 + s.offset(54, 9);
    if icon == Tank {
        b.face(0, &[(32, 198), (462, 133), (594, 161), (554, 226), (196, 281), (59, 256)]);
        for i in 0..6 {
            b.wheel((218 + i * 60, 239 - i * 9), 34, s, true);
        }
        b.face(3, &[(32, 198), (123, 138), (482, 108), (594, 161), (201, 225)]);
        b.face(1, &[(32, 198), (201, 225), (185, 256), (54, 230)]);
        b.face(2, &[(201, 225), (594, 161), (571, 193), (188, 252)]);
        b.face(4, &[(158, 146), (x + 179, y + 18), (385, y), (477, 120), (335, 164)]);
        b.face(2, &[(158, 146), (277, y + 41), (389, y), (477, 120), (335, 164)]);
        b.face(3, &[(164, 152), (226, y + 42), (296, 103), (335, 164)]);
        b.face(1, &[(x, 75), (x + 4, 58), (248, y + 49), (230, y + 74)]);
        return;
    }
    let trailer = icon == Trailer;
    let long = matches!(icon, Bus | Train);
    let tractor = icon == Tractor;
    let end = if tractor { 481 } else { 580 };
    let cab = if long || trailer { end } else { 341 };
    let z = if trailer {
        111
    } else if tractor {
        131
    } else {
        y + 30
    };
    let base = 193 + s.offset(3, 5);
    b.face(0, &[(x, 243), (x + w, 280), (end, 224), (end - 28, 187), (198, 187)]);
    b.face(
        2,
        &[
            (x, base),
            (x + w, base + 35),
            (end, base - 22),
            (end - 7, base + 5),
            (x + w, base + 69),
            (x, base + 36),
        ],
    );
    if !long && !tractor {
        let start = if trailer { x } else { 220 };
        let a = start + w;
        b.face(3, &[(start, y), (a, y + 34), (a, base + 38), (start, base + 3)]);
        b.face(4, &[(start, y), (end - w, roof), (end, roof + 31), (a, y + 34)]);
        b.face(2, &[(a, y + 34), (end, roof + 31), (end, base - 24), (a, base + 38)]);
        b.face(3, &[(a + 6, y + 39), (end - 7, roof + 36), (end - 8, base - 46), (a + 6, base + 7)]);
        b.face(4, &[(a, y + 34), (end, roof + 31), (end - 51, roof + 51), (a + 7, y + 88)]);
        for i in 0..5 {
            let at = a + 21 + (end - a - 40) * i / 4;
            b.face(
                2,
                &[(at, y + 52 - i * 4), (at + 5, y + 51 - i * 4), (at + 5, base - i * 10), (at, base - i * 10)],
            );
        }
        if trailer {
            b.face(1, &[(x + 6, y + 10), (x + w - 7, y + 41), (x + w - 7, base + 28), (x + 7, base - 3)]);
            b.face(3, &[(x + 9, y + 15), (x + w - 12, y + 46), (x + w - 12, base + 18), (x + 9, base - 8)]);
        }
    }
    if !trailer {
        let tail = if tractor { 418 } else { cab };
        let cap = if long { roof + 34 } else { z + 9 };
        b.face(3, &[(x, z), (x + w, z + 34), (x + w, base + 43), (x, base + 11)]);
        b.face(4, &[(x, z), (tail - w, cap - 31), (tail, cap), (x + w, z + 34)]);
        b.face(2, &[(x + w, z + 34), (tail, cap), (tail, base - 15), (x + w, base + 43)]);
        b.face(1, &[(x + 6, z + 8), (x + w - 5, z + 41), (x + w - 5, z + 97), (x + 6, z + 62)]);
        b.face(0, &[(x + 6, z + 62), (x + 65, z + 25), (x + w - 5, z + 41), (x + w - 5, z + 97)]);
        b.face(4, &[(x + 69, z + 25), (x + 76, z + 26), (x + 76, z + 80), (x + 69, z + 79)]);
        b.face(0, &[(x + w + 5, z + 41), (tail - 8, cap + 7), (tail - 8, cap + 59), (x + w + 5, z + 97)]);
        let n = if long { 7 } else { 2 };
        for i in 1..n {
            let xx = x + w + (tail - x - w) * i / n;
            let yy = z + 41 + (cap - z - 34) * i / n;
            b.face(3, &[(xx, yy), (xx + 6, yy), (xx + 6, yy + 57), (xx, yy + 57)]);
        }
        b.face(4, &[(x + w, base + 16), (tail, base - 39), (tail, base - 30), (x + w, base + 28)]);
        b.face(0, &[(x + 24, base - 19), (x + w - 24, base + 4), (x + w - 27, base + 30), (x + 27, base + 1)]);
        b.face(5, &[(x + 3, base - 13), (x + 28, base - 6), (x + 27, base + 8), (x + 3, base)]);
        b.face(
            5,
            &[(x + w - 29, base + 6), (x + w - 3, base + 13), (x + w - 5, base + 27), (x + w - 30, base + 20)],
        );
        if tractor {
            b.face(3, &[(199, 151), (229, y + 4), (366, roof), (412, 121), (403, 169)]);
            b.face(1, &[(212, 124), (238, y + 13), (317, y + 35), (310, 148)]);
            b.face(0, &[(317, 147), (329, y + 35), (365, roof + 17), (395, 125)]);
            b.face(4, &[(218, y), (350, roof - 8), (393, roof + 5), (321, y + 30)]);
        }
    }
    if icon == Train {
        let q = x + w;
        b.face(3, &[(q - 10, y + 20), (q + 63, y - 18), (q + 168, y - 19), (q + 152, y + 6)]);
        b.face(0, &[(q + 12, base - 3), (end, base - 53), (end, base - 37), (q + 12, base + 15)]);
        for door in [q + 35, end - 87] {
            let dy = if door > 400 { 35 } else { 0 };
            b.face(
                1,
                &[
                    (door, z + 40 - dy),
                    (door + 34, z + 36 - dy),
                    (door + 34, base + 21 - dy),
                    (door, base + 25 - dy),
                ],
            );
            b.face(
                4,
                &[
                    (door + 14, z + 38 - dy),
                    (door + 18, z + 38 - dy),
                    (door + 18, base + 22 - dy),
                    (door + 14, base + 23 - dy),
                ],
            );
        }
        b.face(
            2,
            &[
                (x + 25, base + 51),
                (q, base + 84),
                (end - 4, base + 22),
                (end - 1, base + 29),
                (q, base + 93),
                (x + 18, base + 58),
            ],
        );
    }
    let tire = if icon == Train { 25 } else { 38 };
    if !trailer {
        b.wheel((front + 42, 242), tire, s, true);
    }
    if tractor {
        b.wheel((422, 204), 72, s, true);
    } else {
        b.wheel((back, 207), tire, s, true);
        if !long {
            b.wheel((back - 80, 218), tire, s, true);
        }
    }
}
