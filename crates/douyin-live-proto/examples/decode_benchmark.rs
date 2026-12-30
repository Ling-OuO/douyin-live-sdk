use douyin_live_proto::{
    decode_frame, decode_message_payload, DecodedFrame, DecoderConfig, RawEvent,
};
use serde_json::json;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

fn percentile(sorted: &[u64], percentile: usize) -> u64 {
    let index = (sorted.len().saturating_sub(1) * percentile) / 100;
    sorted[index]
}

fn main() {
    let iterations = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(100_000);
    let fixture = std::env::args_os()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("fixtures")
                .join("synthetic")
                .join("proto_v1")
                .join("response_chat_gzip.bin")
        });
    let bytes = std::fs::read(&fixture).expect("read synthetic benchmark fixture");
    let config = DecoderConfig::default();

    let mut checksum = 0_u64;
    for _ in 0..1_000 {
        let (nodes, events) = decode_once(black_box(&bytes), &config);
        checksum = checksum.wrapping_add(nodes).wrapping_add(events);
    }

    let mut latencies = Vec::with_capacity(iterations);
    let started = Instant::now();
    for _ in 0..iterations {
        let iteration_started = Instant::now();
        let (nodes, events) = decode_once(black_box(&bytes), &config);
        checksum = checksum.wrapping_add(nodes).wrapping_add(events);
        latencies.push(
            iteration_started
                .elapsed()
                .as_nanos()
                .min(u128::from(u64::MAX)) as u64,
        );
    }
    let elapsed = started.elapsed();
    black_box(checksum);
    latencies.sort_unstable();
    let mean_ns = latencies
        .iter()
        .map(|value| u128::from(*value))
        .sum::<u128>()
        / (latencies.len().max(1) as u128);

    println!(
        "{:#}",
        json!({
            "warning": "Synthetic parser microbenchmark only; not a live Douyin or DyHub comparison.",
            "fixtureBytes": bytes.len(),
            "iterations": iterations,
            "elapsedMs": elapsed.as_secs_f64() * 1_000.0,
            "framesPerSecond": iterations as f64 / elapsed.as_secs_f64(),
            "latencyNs": {
                "min": latencies.first().copied().unwrap_or_default(),
                "p50": percentile(&latencies, 50),
                "p95": percentile(&latencies, 95),
                "p99": percentile(&latencies, 99),
                "max": latencies.last().copied().unwrap_or_default(),
                "mean": mean_ns
            }
        })
    );
}

fn decode_once(bytes: &[u8], config: &DecoderConfig) -> (u64, u64) {
    let DecodedFrame::Response { response, .. } =
        decode_frame(bytes, config).expect("synthetic frame must decode")
    else {
        panic!("synthetic benchmark fixture must be a response");
    };
    let mut events = 0_u64;
    let mut known = 0_u64;
    for message in response.messages_list {
        match decode_message_payload(&message.method, &message.payload)
            .expect("synthetic message payload must decode")
        {
            RawEvent::Unknown { .. } => {}
            _ => known += 1,
        }
        events += 1;
    }
    (known, events)
}
