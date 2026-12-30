use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[derive(Debug)]
pub struct SessionMetrics {
    started_at: Instant,
    pub frames_received: AtomicU64,
    pub bytes_received: AtomicU64,
    pub frames_rejected: AtomicU64,
    pub messages: AtomicU64,
    pub chats: AtomicU64,
    pub fans_club: AtomicU64,
    pub members: AtomicU64,
    pub banners: AtomicU64,
    pub room_stats: AtomicU64,
    pub room_user_seq: AtomicU64,
    pub ranklist_hour_entrances: AtomicU64,
    pub room_ranks: AtomicU64,
    pub likes: AtomicU64,
    pub social: AtomicU64,
    pub gifts: AtomicU64,
    pub gift_sorts: AtomicU64,
    pub room_data_sync: AtomicU64,
    pub low_pcu_guides: AtomicU64,
    pub low_pcu_guide_chats: AtomicU64,
    pub resident_guests: AtomicU64,
    pub room_comment_topics: AtomicU64,
    pub known_opaque: AtomicU64,
    pub live_status: AtomicU64,
    pub unknown_messages: AtomicU64,
    pub malformed_messages: AtomicU64,
    pub acks_sent: AtomicU64,
    pub heartbeats_sent: AtomicU64,
    pub reconnects: AtomicU64,
    pub dedup_dropped: AtomicU64,
    pub queue_dropped: AtomicU64,
    pub ws_pings_received: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub uptime_ms: u128,
    pub frames_received: u64,
    pub bytes_received: u64,
    pub frames_rejected: u64,
    pub messages: u64,
    pub chats: u64,
    pub fans_club: u64,
    pub members: u64,
    pub banners: u64,
    pub room_stats: u64,
    pub room_user_seq: u64,
    pub ranklist_hour_entrances: u64,
    pub room_ranks: u64,
    pub likes: u64,
    pub social: u64,
    pub gifts: u64,
    pub gift_sorts: u64,
    pub room_data_sync: u64,
    pub low_pcu_guides: u64,
    pub low_pcu_guide_chats: u64,
    pub resident_guests: u64,
    pub room_comment_topics: u64,
    pub known_opaque: u64,
    pub live_status: u64,
    pub unknown_messages: u64,
    pub malformed_messages: u64,
    pub acks_sent: u64,
    pub heartbeats_sent: u64,
    pub reconnects: u64,
    pub dedup_dropped: u64,
    pub queue_dropped: u64,
    pub ws_pings_received: u64,
}

impl Default for SessionMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionMetrics {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            frames_received: AtomicU64::new(0),
            bytes_received: AtomicU64::new(0),
            frames_rejected: AtomicU64::new(0),
            messages: AtomicU64::new(0),
            chats: AtomicU64::new(0),
            fans_club: AtomicU64::new(0),
            members: AtomicU64::new(0),
            banners: AtomicU64::new(0),
            room_stats: AtomicU64::new(0),
            room_user_seq: AtomicU64::new(0),
            ranklist_hour_entrances: AtomicU64::new(0),
            room_ranks: AtomicU64::new(0),
            likes: AtomicU64::new(0),
            social: AtomicU64::new(0),
            gifts: AtomicU64::new(0),
            gift_sorts: AtomicU64::new(0),
            room_data_sync: AtomicU64::new(0),
            low_pcu_guides: AtomicU64::new(0),
            low_pcu_guide_chats: AtomicU64::new(0),
            resident_guests: AtomicU64::new(0),
            room_comment_topics: AtomicU64::new(0),
            known_opaque: AtomicU64::new(0),
            live_status: AtomicU64::new(0),
            unknown_messages: AtomicU64::new(0),
            malformed_messages: AtomicU64::new(0),
            acks_sent: AtomicU64::new(0),
            heartbeats_sent: AtomicU64::new(0),
            reconnects: AtomicU64::new(0),
            dedup_dropped: AtomicU64::new(0),
            queue_dropped: AtomicU64::new(0),
            ws_pings_received: AtomicU64::new(0),
        }
    }

    pub fn inc(counter: &AtomicU64, amount: u64) {
        counter.fetch_add(amount, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            uptime_ms: self.started_at.elapsed().as_millis(),
            frames_received: self.frames_received.load(Ordering::Relaxed),
            bytes_received: self.bytes_received.load(Ordering::Relaxed),
            frames_rejected: self.frames_rejected.load(Ordering::Relaxed),
            messages: self.messages.load(Ordering::Relaxed),
            chats: self.chats.load(Ordering::Relaxed),
            fans_club: self.fans_club.load(Ordering::Relaxed),
            members: self.members.load(Ordering::Relaxed),
            banners: self.banners.load(Ordering::Relaxed),
            room_stats: self.room_stats.load(Ordering::Relaxed),
            room_user_seq: self.room_user_seq.load(Ordering::Relaxed),
            ranklist_hour_entrances: self.ranklist_hour_entrances.load(Ordering::Relaxed),
            room_ranks: self.room_ranks.load(Ordering::Relaxed),
            likes: self.likes.load(Ordering::Relaxed),
            social: self.social.load(Ordering::Relaxed),
            gifts: self.gifts.load(Ordering::Relaxed),
            gift_sorts: self.gift_sorts.load(Ordering::Relaxed),
            room_data_sync: self.room_data_sync.load(Ordering::Relaxed),
            low_pcu_guides: self.low_pcu_guides.load(Ordering::Relaxed),
            low_pcu_guide_chats: self.low_pcu_guide_chats.load(Ordering::Relaxed),
            resident_guests: self.resident_guests.load(Ordering::Relaxed),
            room_comment_topics: self.room_comment_topics.load(Ordering::Relaxed),
            known_opaque: self.known_opaque.load(Ordering::Relaxed),
            live_status: self.live_status.load(Ordering::Relaxed),
            unknown_messages: self.unknown_messages.load(Ordering::Relaxed),
            malformed_messages: self.malformed_messages.load(Ordering::Relaxed),
            acks_sent: self.acks_sent.load(Ordering::Relaxed),
            heartbeats_sent: self.heartbeats_sent.load(Ordering::Relaxed),
            reconnects: self.reconnects.load(Ordering::Relaxed),
            dedup_dropped: self.dedup_dropped.load(Ordering::Relaxed),
            queue_dropped: self.queue_dropped.load(Ordering::Relaxed),
            ws_pings_received: self.ws_pings_received.load(Ordering::Relaxed),
        }
    }
}
