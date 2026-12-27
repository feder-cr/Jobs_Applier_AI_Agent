//! What time it is, for the words of a page: "5 hours ago", "Yesterday, 8:24 AM".
//!
//! The clock is never read while something is drawn, or the server and the browser would write different words. The page
//! begins with the server's time, and once the program is there it goes on with the person's own, in their own zone.
use chrono::{DateTime, FixedOffset};
use contract::Time;
use dioxus::prelude::*;
use rules::words;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How often an open page looks at the clock again.
const EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Moment {
    ms: i64,
    /// How many minutes the clocks here are before those of Greenwich.
    east: i32,
}

impl Moment {
    fn read() -> Self {
        #[cfg(target_arch = "wasm32")]
        return Self {
            ms: js_sys::Date::now() as i64,
            east: -(js_sys::Date::new_0().get_timezone_offset() as i32),
        };
        #[cfg(not(target_arch = "wasm32"))]
        Self {
            ms: chrono::Utc::now().timestamp_millis(),
            east: 0,
        }
    }

    fn here(self) -> DateTime<FixedOffset> {
        let zone = FixedOffset::east_opt(self.east * 60);
        let zone = zone.unwrap_or_else(|| FixedOffset::east_opt(0).expect("this is a zone"));
        DateTime::from_timestamp_millis(self.ms)
            .unwrap_or_default()
            .with_timezone(&zone)
    }
}

/// Now, while the page is open.
#[derive(Clone, Copy, PartialEq)]
pub struct Now(Signal<Moment>);

pub fn use_now() -> Now {
    let drawn = use_server_cached(Moment::read);
    let mut now = use_signal(|| drawn);
    use_effect(move || {
        spawn(async move {
            loop {
                now.set(Moment::read());
                dioxus_timers::sleep(EVERY).await;
            }
        });
    });
    Now(now)
}

impl Now {
    /// The time itself, for [`rules::words`].
    pub fn here(self) -> DateTime<FixedOffset> {
        (self.0)().here()
    }

    /// Inside a sentence: "3 hours ago", "yesterday".
    pub fn ago(self, time: &Time) -> String {
        words::ago(time, &self.here())
    }

    /// "Today, 9:12 AM", "December 21, 7:32 PM"
    pub fn moment(self, time: &Time) -> String {
        words::moment(time, &self.here())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_day_is_the_one_of_the_person() {
        let late = Time::new("2026-12-21T23:30:00Z");
        let ms = 1_798_070_400_000; // 2026-12-24T00:00:00Z
        let said = |east| words::moment(&late, &Moment { ms, east }.here());
        assert_eq!(said(0), "December 21, 11:30 PM");
        assert_eq!(said(60), "December 22, 12:30 AM");
        assert_eq!(said(-480), "December 21, 3:30 PM");
        assert_eq!(said(99_999), said(0), "a clock that makes no sense");
    }
}
