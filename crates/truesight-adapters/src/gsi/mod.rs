//! Dota 2 Game State Integration (GSI) adapter.
//!
//! - `json`: bounded structural JSON reader.
//! - `payload`: GSI JSON payloads and custom commands to `DraftEvent`s.
//! - `queue`: bounded, coalescing draft event queue.
//! - `listener`: loopback HTTP listener feeding the queue.
//! - `redact`: removes what identifies a person from a payload.
//! - `share`: sends redacted payloads to the developers, only after the user agreed.

mod json;
mod listener;
mod payload;
mod queue;
mod redact;
mod share;
#[cfg(test)]
mod tests;

pub use listener::{
    BoundedGsiListener, GSI_QUEUE_CAPACITY, MAX_GSI_PAYLOAD_BYTES, validate_gsi_bind_addr,
};
pub use payload::parse_gsi_json_events;
pub use queue::{BoundedDraftQueue, EventQueueStats};
pub use share::SHARE_ENDPOINT;
