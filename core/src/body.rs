//! Both Body and Fitness edit this one value model. No persistent pointers,
//! pending body snapshots or writes on reset. Strength owns the muscle tier.
//! See Kerosene research/training/NOTES.md and worldsmith by worldsmithh.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Track {
    pub tier: u32,
    pub points: u32,
    pub workouts: u32,
}

impl Track {
    pub const fn new(tier: u32, points: u32, workouts: u32) -> Self {
        Self { tier, points, workouts }
    }

    pub fn threshold(self, k: usize) -> Option<u32> {
        (k < 2 && self.tier < 3).then(|| (self.tier + 1) * 30)
    }

    // Only offer effort below promotion. The game owns promotion and
    // settlement. Focus has no known session threshold, so cap manual input.
    pub fn editable_points(self, k: usize) -> u32 {
        self.threshold(k).map_or(90, |limit| limit - 1).max(self.points)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    pub tracks: [Track; 3],
    pub weight: u32,
    pub shape: u32,
    pub ranks: [u32; 5],
}

pub fn top(who: usize, k: usize) -> u32 {
    if who == 1 && k == 0 { 4 } else { 3 }
}

pub const PRESETS: [[u32; 3]; 7] = [
    [0, 0, 0], [1, 1, 1], [2, 2, 1], [1, 3, 2], [3, 1, 1], [1, 1, 3], [3, 3, 3],
];

impl Stats {
    pub fn valid(self, who: usize) -> bool {
        who < 2 && self.weight < 4
            && self.tracks.iter().enumerate().all(|(i, t)| t.tier <= top(who, i)
                && t.points <= 10000 && t.workouts <= if i == 2 { 0 } else { 3 })
            && self.shape == self.body_type()
            && self.ranks[..2].iter().chain(self.ranks[4..].iter()).all(|v| (1..=1000).contains(v))
            && self.ranks[2..4].iter().all(|&v| v <= 100)
    }

    pub fn body_type(self) -> u32 {
        (self.tracks[0].tier * 4 + self.weight).min(16)
    }

    pub fn appearance(self, who: usize) -> [u32; 2] {
        let muscle = [[40, 60, 80, 100, 100], [40, 60, 80, 90, 100]][who][self.tracks[0].tier as usize];
        [muscle, if self.shape == 16 { 40 } else { 40 + 20 * self.weight }]
    }

    fn reshape(&mut self, who: usize, strength_changed: bool) {
        let special = self.shape == 16;
        self.shape = self.body_type();
        let [m, w] = self.appearance(who);
        if strength_changed { self.ranks[2] = m; }
        if !strength_changed || special != (self.shape == 16) { self.ranks[3] = w; }
    }

    pub fn weight(&mut self, who: usize, grade: u32) {
        if grade < 4 && grade != self.weight {
            self.weight = grade;
            self.reshape(who, false);
        }
    }

    pub fn level(&mut self, who: usize, k: usize, tier: u32) -> Option<()> {
        let prev = self.tracks.get(k)?.tier;
        if tier > top(who, k) { return None; }
        if tier == prev { return Some(()); }
        if let Some(cap_at) = [Some(0), Some(1), Some(4)].get(k).copied().flatten() {
            let cap = self.ranks[cap_at].checked_add(10 * tier.min(3))?.checked_sub(10 * prev.min(3))?;
            if !(1..=1000).contains(&cap) { return None; }
            self.ranks[cap_at] = cap;
        }
        self.tracks[k] = Track::new(tier, 0, 0);
        if k == 0 { self.reshape(who, true); }
        Some(())
    }

    pub fn body(&mut self, who: usize, id: u32) -> Option<()> {
        if id > 15 + who as u32 { return None; }
        self.level(who, 0, id / 4)?;
        if id != 16 { self.weight(who, id % 4); }
        Some(())
    }

    pub fn preset(mut self, who: usize, preset: usize) -> Option<Self> {
        for (k, &tier) in PRESETS.get(preset)?.iter().enumerate() {
            if k == 0 && self.tracks[0].tier == 4 && preset == PRESETS.len() - 1 { continue; }
            self.level(who, k, tier)?;
        }
        Some(self)
    }

    pub fn base_caps(self) -> Option<[u32; 3]> {
        let base = |rank: u32, tier: u32| rank.checked_sub(10 * tier.min(3)).filter(|n| (1..=970).contains(n));
        Some([base(self.ranks[0], self.tracks[0].tier)?, base(self.ranks[1], self.tracks[1].tier)?,
            base(self.ranks[4], self.tracks[2].tier)?])
    }
}

#[cfg(test)]
impl Stats {
    pub fn sample() -> Self {
        Self { tracks: [Track::new(1, 21, 1), Track::new(1, 42, 1), Track::new(1, 32, 0)],
            weight: 1, shape: 5, ranks: [117, 110, 60, 60, 120] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tier_pairs_pay_only_the_difference_and_preserve_unrelated_progress() {
        for who in 0..2 {
            for k in 0..3 {
                for from in 0..=top(who,k) {
                    for to in 0..=top(who,k) {
                        let mut s = Stats::sample();
                        s.level(who,k,from).unwrap();
                        let prev = s;
                        s.level(who,k,to).unwrap();
                        assert!(s.valid(who));
                        for j in 0..3 {
                            if j != k || from == to { assert_eq!(s.tracks[j],prev.tracks[j]); }
                            else { assert_eq!(s.tracks[j],Track::new(to,0,0)); }
                        }
                        assert_eq!(s.base_caps(),Some([107,100,110]));
                        let applied = s;
                        s.level(who,k,to).unwrap();
                        assert_eq!(s,applied);
                        s.level(who,k,from).unwrap();
                        assert_eq!(s.ranks,prev.ranks);
                    }
                }
            }
        }
    }

    #[test]
    fn body_types_and_special_strength_respect_the_weight_and_character() {
        for who in 0..2 {
            for id in 0..=15 + who as u32 {
                let mut s = Stats::sample();
                s.body(who,id).unwrap();
                assert!(s.valid(who));
                assert_eq!(s.shape,id);
                for grade in 0..4 {
                    let before = s;
                    s.weight(who,grade);
                    assert_eq!(s.tracks,before.tracks);
                    assert_eq!(s.ranks[..3],before.ranks[..3]);
                    assert_eq!(s.ranks[2..4],s.appearance(who));
                    assert!(s.valid(who));
                    if id == 16 {
                        assert_eq!(s.shape,16);
                        let mut max = s.preset(who,6).unwrap();
                        assert_eq!(max.tracks[0].tier,4);
                        assert_eq!(max.ranks,[137,130,100,40,140]);
                        max.level(who,0,3).unwrap();
                        assert_eq!(max.ranks,[137,130,90,40 + grade * 20,140]);
                    }
                }
            }
        }
        let mut s = Stats::sample();
        assert_eq!(s.body(0,16),None);
        assert_eq!(s.level(1,1,4),None);
        assert_eq!(s.level(1,2,4),None);
    }

    #[test]
    fn refuse_invalid_field_combinations_and_impossible_rewards() {
        let s = Stats::sample();
        assert!(!Stats { shape: 16, ..s }.valid(0));
        assert!(!Stats { weight: 4, ..s }.valid(1));
        let mut bad = s;
        bad.tracks[2].workouts = 1;
        assert!(!bad.valid(1));
        let mut bad = s;
        bad.tracks[0].tier = u32::MAX;
        assert!(!bad.valid(0));
        let mut bad = s;
        bad.ranks[1] = 9;
        assert_eq!(bad.level(0,1,0),None);
        bad.ranks[1] = 999;
        assert_eq!(bad.level(0,1,2),None);
    }
}
