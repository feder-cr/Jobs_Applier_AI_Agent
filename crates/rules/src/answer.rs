//! What a page makes of an answer from the server, or of none.

use contract::{ApiError, Reply};

/// No answer came: the connection broke, or the server did not say anything that can be read.
pub fn no_answer() -> ApiError {
    ApiError::new(0, "unreachable", "AIHawk did not answer.")
}

/// Whether trying again later can help without anything being changed.
pub fn passes(error: &ApiError) -> bool {
    matches!(error.code.as_str(), "unreachable" | "rate_limited" | "unavailable")
}

/// Reads what the person waits for, also over a bad connection: again after a moment, and not for ever. `wait` lets that
/// many milliseconds pass.
pub async fn patiently<T>(mut read: impl AsyncFnMut() -> Reply<T>, wait: impl AsyncFn(u32)) -> Reply<T> {
    for pause in [1000, 3000] {
        if let Ok(value) = read().await {
            return Ok(value);
        }
        wait(pause).await;
    }
    read().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_the_person_waits_for_is_asked_for_again_after_a_bad_moment_and_not_for_ever() {
        let mut asked = 0;
        let later = async || {
            asked += 1;
            match asked {
                1 => Err(no_answer()),
                2 => Err(ApiError::new(503, "unavailable", "Not now.")),
                _ => Ok("here"),
            }
        };
        assert_eq!(patiently(later, async |_| {}).await, Ok("here"));
        assert_eq!(asked, 3);

        let mut asked = 0;
        let never = async || {
            asked += 1;
            Err::<(), _>(no_answer())
        };
        assert_eq!(patiently(never, async |_| {}).await, Err(no_answer()));
        assert_eq!(asked, 3);
    }
}
