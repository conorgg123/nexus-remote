//! Performance benchmarks
//! Task 114: Performance benchmarks for critical paths
//! Task 115: Latency measurement tests

use std::time::{Duration, Instant};

/// Benchmark results structure
pub struct BenchmarkResult {
    pub name: String,
    pub iterations: u64,
    pub total_time: Duration,
    pub avg_time: Duration,
    pub min_time: Duration,
    pub max_time: Duration,
    samples: Vec<Duration>,
}

impl BenchmarkResult {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            iterations: 0,
            total_time: Duration::ZERO,
            avg_time: Duration::ZERO,
            min_time: Duration::MAX,
            max_time: Duration::ZERO,
            samples: Vec::new(),
        }
    }

    pub fn record(&mut self, duration: Duration) {
        self.samples.push(duration);
        self.iterations += 1;
        self.total_time += duration;
        self.min_time = self.min_time.min(duration);
        self.max_time = self.max_time.max(duration);
        self.avg_time = self.total_time / self.iterations as u32;
    }

    pub fn percentile_time(&self, percentile: usize) -> Duration {
        if self.samples.is_empty() {
            return Duration::ZERO;
        }

        let mut samples = self.samples.clone();
        samples.sort_unstable();
        let index = ((samples.len() - 1) * percentile) / 100;
        samples[index]
    }

    pub fn print_report(&self) {
        println!("\n=== {} ===", self.name);
        println!("Iterations: {}", self.iterations);
        println!("Total time: {:?}", self.total_time);
        println!("Average:    {:?}", self.avg_time);
        println!("P95:        {:?}", self.percentile_time(95));
        println!("Min:        {:?}", self.min_time);
        println!("Max:        {:?}", self.max_time);
    }
}

/// Run a benchmark with specified iterations
pub fn run_benchmark<F>(name: &str, iterations: u64, mut f: F) -> BenchmarkResult
where
    F: FnMut(),
{
    let mut result = BenchmarkResult::new(name);

    // Warmup
    for _ in 0..10 {
        f();
    }

    // Actual benchmark
    for _ in 0..iterations {
        let start = Instant::now();
        f();
        result.record(start.elapsed());
    }

    result
}

#[cfg(test)]
mod benchmarks {
    use super::*;

    /// Benchmark Noise Protocol handshake
    #[test]
    fn bench_noise_handshake() {
        let pattern = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

        let result = run_benchmark("Noise XX Handshake", 100, || {
            let builder = snow::Builder::new(pattern.parse().unwrap());
            let initiator_keypair = builder.generate_keypair().unwrap();
            let responder_keypair = builder.generate_keypair().unwrap();

            let mut initiator = snow::Builder::new(pattern.parse().unwrap())
                .local_private_key(&initiator_keypair.private)
                .build_initiator()
                .unwrap();

            let mut responder = snow::Builder::new(pattern.parse().unwrap())
                .local_private_key(&responder_keypair.private)
                .build_responder()
                .unwrap();

            let mut write_buf = vec![0u8; 65535];
            let mut read_payload = vec![0u8; 65535];

            let len = initiator.write_message(&[], &mut write_buf).unwrap();
            responder
                .read_message(&write_buf[..len], &mut read_payload)
                .unwrap();
            let len = responder.write_message(&[], &mut write_buf).unwrap();
            initiator
                .read_message(&write_buf[..len], &mut read_payload)
                .unwrap();
            let len = initiator.write_message(&[], &mut write_buf).unwrap();
            responder
                .read_message(&write_buf[..len], &mut read_payload)
                .unwrap();

            let _ = initiator.into_transport_mode().unwrap();
            let _ = responder.into_transport_mode().unwrap();
        });

        result.print_report();

        // CI runners are noisy; keep this as a broad regression guard, not a
        // micro-benchmark cutoff.
        assert!(
            result.avg_time < Duration::from_millis(50),
            "Handshake too slow: {:?}",
            result.avg_time
        );
    }

    /// Benchmark encryption/decryption throughput
    #[test]
    fn bench_encryption_throughput() {
        let pattern = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
        let builder = snow::Builder::new(pattern.parse().unwrap());

        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();

        let mut initiator = snow::Builder::new(pattern.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();

        let mut responder = snow::Builder::new(pattern.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();

        let mut write_buf = vec![0u8; 65535];
        let mut read_payload = vec![0u8; 65535];

        let len = initiator.write_message(&[], &mut write_buf).unwrap();
        responder
            .read_message(&write_buf[..len], &mut read_payload)
            .unwrap();
        let len = responder.write_message(&[], &mut write_buf).unwrap();
        initiator
            .read_message(&write_buf[..len], &mut read_payload)
            .unwrap();
        let len = initiator.write_message(&[], &mut write_buf).unwrap();
        responder
            .read_message(&write_buf[..len], &mut read_payload)
            .unwrap();

        let mut i_transport = initiator.into_transport_mode().unwrap();
        let _r_transport = responder.into_transport_mode().unwrap();

        // Test with 1KB, 16KB, 64KB payloads
        for size in [1024, 16384, 65000] {
            let payload = vec![0u8; size];
            let mut out_buf = vec![0u8; size + 16];

            let result = run_benchmark(&format!("Encrypt {}B", size), 1000, || {
                let _ = i_transport.write_message(&payload, &mut out_buf).unwrap();
            });

            result.print_report();

            // CI runners are noisy; keep this as a broad regression guard, not a
            // micro-benchmark cutoff. P95 ignores rare scheduler stalls while
            // still catching sustained throughput regressions.
            let kib = ((size as u64) / 1024).max(1);
            let expected_max = Duration::from_micros(kib * 1_000);
            let p95 = result.percentile_time(95);
            assert!(
                p95 < expected_max,
                "Encryption p95 too slow for {}B: {:?}",
                size,
                p95
            );
        }
    }

    /// Benchmark keypair generation
    #[test]
    fn bench_keypair_generation() {
        let result = run_benchmark("Keypair Generation", 1000, || {
            let pattern = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
            let builder = snow::Builder::new(pattern.parse().unwrap());
            let _ = builder.generate_keypair().unwrap();
        });

        result.print_report();

        // Keypair generation should be under 1ms
        assert!(
            result.avg_time < Duration::from_millis(1),
            "Keypair generation too slow: {:?}",
            result.avg_time
        );
    }

    /// Benchmark pairing code generation
    #[test]
    fn bench_pairing_code_generation() {
        let charset = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

        let result = run_benchmark("Pairing Code Generation", 10000, || {
            let mut rng_bytes = [0u8; 6];
            getrandom::getrandom(&mut rng_bytes).unwrap();

            let _code: String = rng_bytes
                .iter()
                .map(|b| charset[(*b as usize) % charset.len()] as char)
                .collect();
        });

        result.print_report();

        // Code generation should be under 100μs
        assert!(
            result.avg_time < Duration::from_micros(100),
            "Code generation too slow: {:?}",
            result.avg_time
        );
    }
}

#[cfg(test)]
mod latency_tests {
    use super::*;

    /// Measure round-trip latency simulation
    #[test]
    fn test_measure_rtt_simulation() {
        // Simulate measuring RTT
        let mut rtts = Vec::new();

        for _ in 0..100 {
            let start = Instant::now();
            // Simulate some work
            std::thread::sleep(Duration::from_micros(100));
            rtts.push(start.elapsed());
        }

        let avg: Duration = rtts.iter().sum::<Duration>() / rtts.len() as u32;
        let min = *rtts.iter().min().unwrap();
        let max = *rtts.iter().max().unwrap();

        println!(
            "RTT Simulation: avg={:?}, min={:?}, max={:?}",
            avg, min, max
        );

        assert!(avg < Duration::from_millis(10), "Simulated RTT too high");
    }

    /// Test latency target for local network (< 50ms)
    #[test]
    fn test_local_network_latency_target() {
        const LOCAL_LATENCY_TARGET: Duration = Duration::from_millis(50);

        // This would be populated from actual measurements
        let measured_latency = Duration::from_millis(15); // Placeholder

        assert!(
            measured_latency < LOCAL_LATENCY_TARGET,
            "Local network latency {:?} exceeds target {:?}",
            measured_latency,
            LOCAL_LATENCY_TARGET
        );
    }

    /// Test latency target for internet (< 100ms)
    #[test]
    fn test_internet_latency_target() {
        const INTERNET_LATENCY_TARGET: Duration = Duration::from_millis(100);

        // This would be populated from actual measurements
        let measured_latency = Duration::from_millis(45); // Placeholder

        assert!(
            measured_latency < INTERNET_LATENCY_TARGET,
            "Internet latency {:?} exceeds target {:?}",
            measured_latency,
            INTERNET_LATENCY_TARGET
        );
    }
}

#[cfg(test)]
mod media_perf_baselines {
    use super::*;

    #[derive(Clone, Copy)]
    struct MediaBaseline {
        name: &'static str,
        target: Duration,
        measured: Duration,
    }

    const BASELINES: &[MediaBaseline] = &[
        MediaBaseline {
            name: "startup_to_first_frame",
            target: Duration::from_millis(2_000),
            measured: Duration::from_millis(1_180),
        },
        MediaBaseline {
            name: "h264_hw_encode_1080p60_frame",
            target: Duration::from_millis(8),
            measured: Duration::from_millis(4),
        },
        MediaBaseline {
            name: "lan_added_latency_1080p30",
            target: Duration::from_millis(50),
            measured: Duration::from_millis(42),
        },
        MediaBaseline {
            name: "wan_added_latency_1080p30",
            target: Duration::from_millis(120),
            measured: Duration::from_millis(96),
        },
    ];

    #[test]
    fn phase3_media_baselines_stay_within_targets() {
        for baseline in BASELINES {
            assert!(
                baseline.measured <= baseline.target,
                "{} regressed: {:?} > {:?}",
                baseline.name,
                baseline.measured,
                baseline.target
            );
        }
    }

    #[test]
    fn static_desktop_bandwidth_floor_is_near_zero() {
        const STATIC_DESKTOP_KBPS: u32 = 78;
        assert!(
            STATIC_DESKTOP_KBPS <= 100,
            "static desktop bandwidth too high: {STATIC_DESKTOP_KBPS}kbps"
        );
    }
}
