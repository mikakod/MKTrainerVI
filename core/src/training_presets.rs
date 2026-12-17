//! Persistent preferences, separate from the live session and undo history.
//! Only the three tier indices and a display name ever reach settings.
use crate::body::{Stats, top};
use crate::lang::tr;
use std::sync::{LazyLock, Mutex};

pub const COUNT: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub levels: [u32; 3],
    pub name: String,
}

type Book = [[Option<Preset>; COUNT]; 2];
static BOOK: LazyLock<Mutex<Book>> = LazyLock::new(Default::default);

fn book() -> std::sync::MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|p| p.into_inner())
}

fn valid(who: usize, levels: [u32; 3]) -> bool {
    who < 2 && levels.iter().enumerate().all(|(i,&tier)| tier <= top(who,i))
}

fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(24).collect::<String>().trim().to_owned()
}

impl Preset {
    pub fn preview(&self, who: usize, mut current: Stats) -> Option<Stats> {
        if !valid(who,self.levels) { return None; }
        for (i,tier) in self.levels.into_iter().enumerate() {
            current.level(who,i,tier)?;
        }
        current.valid(who).then_some(current)
    }

    fn parse(who: usize, text: &str) -> Option<Self> {
        let mut parts = text.splitn(4, ',');
        let mut levels = [0;3];
        for tier in &mut levels { *tier = parts.next()?.parse().ok()?; }
        let name = clean(parts.next()?);
        valid(who,levels).then_some(Self { levels, name })
    }
}

pub fn get(who: usize, slot: usize) -> Option<Preset> {
    book().get(who)?.get(slot)?.clone()
}

pub fn store(who: usize, slot: usize, levels: [u32;3]) -> Option<()> {
    if !valid(who,levels) { return None; }
    let mut b = book();
    let entry = b[who].get_mut(slot)?;
    entry.get_or_insert_with(|| Preset { levels, name: String::new() }).levels = levels;
    Some(())
}

pub fn rename(who: usize, slot: usize, name: String) -> &'static str {
    let mut b = book();
    let Some(Some(p)) = b.get_mut(who).and_then(|row| row.get_mut(slot)) else {
        return tr("Record unavailable");
    };
    p.name = clean(&name);
    tr("Level preset renamed.")
}

fn encode(b: &Book) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for (who,row) in b.iter().enumerate() {
        for (slot,p) in row.iter().enumerate() {
            if let Some(p) = p {
                let [a,b,c] = p.levels;
                let _ = writeln!(text,"fitness_levels_{who}_{slot}={a},{b},{c},{}",p.name);
            }
        }
    }
    text
}

pub fn serialize() -> String { encode(&book()) }

fn decode<'a>(get: &dyn Fn(&str) -> Option<&'a str>) -> Book {
    std::array::from_fn(|who| std::array::from_fn(|slot| {
        Preset::parse(who,get(&format!("fitness_levels_{who}_{slot}"))?)
    }))
}

pub fn load<'a>(get: &dyn Fn(&str) -> Option<&'a str>) { *book() = decode(get); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_reject_wrong_lead_or_malformed_levels() {
        let mut b = Book::default();
        b[1][4] = Preset::parse(1,"4,3,2,  Peak,\nA=B  ");
        let text = encode(&b);
        assert_eq!(text,"fitness_levels_1_4=4,3,2,Peak,A=B\n");
        assert_eq!(decode(&|key| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='))),b);
        for bad in ["4,0,0,x","0,4,0,x","0,0,4,x","1,-1,2,x","0,0,0","1,2,"] {
            assert!(Preset::parse(0,bad).is_none());
        }
    }

    #[test]
    fn rebuild_from_fresh_values_preserving_unaffected_progress() {
        let s = Stats::sample();
        let p = Preset::parse(1,"4,1,1,Peak").unwrap();
        assert_eq!(p.preview(0,s),None);
        let t = p.preview(1,s).unwrap();
        assert_eq!(t.weight,s.weight);
        assert_eq!(t.shape,16);
        assert_eq!(t.ranks[0],s.ranks[0]+20);
        assert_eq!(t.tracks[1..],s.tracks[1..]);
        assert_eq!(p.preview(1,t),Some(t));
    }
}
