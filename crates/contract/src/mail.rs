//! What employers wrote to the person's AIHawk address.

use crate::ids::MessageId;
use crate::shape::shape;
use crate::time::Time;

shape! {
    Message {
        message_id: MessageId,
        from: String,
        from_name: String | null,
        subject: String | null,
        preview: String | null,
        received_at: Time,
        /// A code to type somewhere, which is of use only for minutes.
        is_code: bool,
    }

    MessageDetail { #[serde(flatten)] message: Message, to: String, text: String }

    MessagePage { messages: Vec<Message>, next_cursor: String | null }

    #[derive(Default)]
    PageInput {
        #[garde(range(min = 1, max = 100))]
        limit?: i64,
        #[garde(length(chars, max = 400))]
        cursor?: String,
    }
}
