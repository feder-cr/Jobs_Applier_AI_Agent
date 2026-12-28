mod client;
mod twin;

use contract::WhichJob;
use uuid::Uuid;

use super::*;

/// Jane, for a job, with a review.
fn body(listing: &str) -> ApplicationBody {
    ApplicationBody {
        job: WhichJob::Listing {
            listing_id: listing.into(),
        },
        review_before_submit: true,
        candidate: Candidate {
            first_name: "Jane".into(),
            last_name: "Doe".into(),
            email: "jane@inbox.example.com".into(),
            phone: "+1 312 555 0123".into(),
            ..Default::default()
        },
    }
}

fn ids() -> ApplicationIds {
    ApplicationIds {
        idempotency_key: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
    }
}

/// What a decision about a form looks like.
fn decision(review_id: &str, decision: ReviewDecision, edits: &[(&str, &str)]) -> ReviewApplicationRequest {
    let edit = |&(field, value): &(&str, &str)| ReviewEdit {
        field_id: field.into(),
        value: Some(value.into()),
    };
    ReviewApplicationRequest {
        review_id: review_id.into(),
        decision,
        edits: Some(edits.iter().map(edit).collect()),
        validate_only: None,
    }
}
