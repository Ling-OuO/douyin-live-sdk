use crate::events::EventEnvelope;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use thiserror::Error;
use tokio::sync::mpsc;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum QueueError {
    #[error("event queue is full")]
    Full,
    #[error("event receiver has been closed")]
    Closed,
}

#[derive(Debug, Default)]
pub struct QueueMetrics {
    pub enqueued: AtomicU64,
    pub dropped_full: AtomicU64,
    pub dropped_closed: AtomicU64,
}

#[derive(Debug, Clone)]
pub struct BoundedEventQueue {
    sender: mpsc::Sender<EventEnvelope>,
    metrics: Arc<QueueMetrics>,
    capacity: usize,
}

#[derive(Debug)]
pub struct EventReceiver {
    receiver: mpsc::Receiver<EventEnvelope>,
    metrics: Arc<QueueMetrics>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct QueueSnapshot {
    pub capacity: usize,
    pub enqueued: u64,
    pub dropped_full: u64,
    pub dropped_closed: u64,
}

impl BoundedEventQueue {
    pub fn channel(capacity: usize) -> (Self, EventReceiver) {
        let capacity = capacity.max(1);
        let (sender, receiver) = mpsc::channel(capacity);
        let metrics = Arc::new(QueueMetrics::default());
        (
            Self {
                sender,
                metrics: metrics.clone(),
                capacity,
            },
            EventReceiver { receiver, metrics },
        )
    }

    pub fn try_emit(&self, event: EventEnvelope) -> Result<(), QueueError> {
        match self.sender.try_send(event) {
            Ok(()) => {
                self.metrics.enqueued.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.metrics.dropped_full.fetch_add(1, Ordering::Relaxed);
                Err(QueueError::Full)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                self.metrics.dropped_closed.fetch_add(1, Ordering::Relaxed);
                Err(QueueError::Closed)
            }
        }
    }

    pub async fn emit(&self, event: EventEnvelope) -> Result<(), QueueError> {
        match self.sender.send(event).await {
            Ok(()) => {
                self.metrics.enqueued.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(_) => {
                self.metrics.dropped_closed.fetch_add(1, Ordering::Relaxed);
                Err(QueueError::Closed)
            }
        }
    }

    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            capacity: self.capacity,
            enqueued: self.metrics.enqueued.load(Ordering::Relaxed),
            dropped_full: self.metrics.dropped_full.load(Ordering::Relaxed),
            dropped_closed: self.metrics.dropped_closed.load(Ordering::Relaxed),
        }
    }
}

impl EventReceiver {
    pub async fn recv(&mut self) -> Option<EventEnvelope> {
        self.receiver.recv().await
    }

    pub fn try_recv(&mut self) -> Result<EventEnvelope, mpsc::error::TryRecvError> {
        self.receiver.try_recv()
    }

    pub fn metrics(&self) -> Arc<QueueMetrics> {
        self.metrics.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::EventKind;

    fn event(id: &str) -> EventEnvelope {
        EventEnvelope {
            id: id.to_string(),
            room_id: "room".to_string(),
            timestamp: 1,
            received_at: 2,
            kind: EventKind::LiveStatus {
                status: crate::events::LiveStatus::Live,
                reason: "test".to_string(),
                previous: None,
            },
        }
    }

    #[test]
    fn full_queue_reports_backpressure_without_blocking() {
        let (queue, _receiver) = BoundedEventQueue::channel(1);
        assert_eq!(queue.try_emit(event("1")), Ok(()));
        assert_eq!(queue.try_emit(event("2")), Err(QueueError::Full));
        let snapshot = queue.snapshot();
        assert_eq!(snapshot.enqueued, 1);
        assert_eq!(snapshot.dropped_full, 1);
    }
}
