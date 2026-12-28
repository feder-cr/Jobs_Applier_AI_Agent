//! How often a page asks again how something goes: soon after it moved, and then less and less often. It rests while nobody
//! can see the page.

/// Counted in seconds, by whoever calls [`Pace::is_time`] each second.
pub struct Pace {
    pub is_hidden: bool,
    first: f32,
    slower: f32,
    longest: f32,
    /// Until the next look, and after that one.
    rest: f32,
    pause: f32,
}

impl Pace {
    /// `first` until the first look, each pause `slower` times the one before, and none over `longest`.
    pub fn new(first: f32, slower: f32, longest: f32) -> Self {
        Self {
            is_hidden: false,
            first,
            slower,
            longest,
            rest: first,
            pause: first,
        }
    }

    /// Something moved.
    pub fn wake(&mut self) {
        self.rest = self.first;
        self.pause = self.first;
    }

    /// A second went by. True when it is time to look.
    pub fn is_time(&mut self) -> bool {
        self.rest -= 1.0;
        if self.is_hidden || self.rest > 0.0 {
            return false;
        }
        self.pause = (self.pause * self.slower).min(self.longest);
        self.rest = self.pause;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_less_and_less_often_and_not_while_nobody_sees_the_page() {
        let mut pace = Pace::new(1.0, 1.3, 10.0);
        let looks = |pace: &mut Pace, seconds: usize| (0..seconds).filter(|_| pace.is_time()).count();
        assert_eq!(looks(&mut pace, 1), 1, "a second after it began");
        assert!((8..20).contains(&looks(&mut pace, 60)));
        assert_eq!(looks(&mut pace, 100), 10);
        pace.is_hidden = true;
        assert_eq!(looks(&mut pace, 100), 0);
        pace.is_hidden = false;
        assert_eq!(looks(&mut pace, 1), 1, "at once when they are back");
        pace.wake();
        assert_eq!(looks(&mut pace, 2), 1, "soon again after something moved");
    }
}
