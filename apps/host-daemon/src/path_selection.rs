#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidatePath {
    Direct { rtt_ms: u32 },
    Relay { rtt_ms: u32 },
}

pub fn choose_best_path(paths: &[CandidatePath]) -> Option<CandidatePath> {
    paths.iter().copied().min_by_key(|path| match path {
        CandidatePath::Direct { rtt_ms } => (*rtt_ms, 0),
        CandidatePath::Relay { rtt_ms } => (*rtt_ms, 1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_lowest_latency_path() {
        assert_eq!(
            choose_best_path(&[
                CandidatePath::Direct { rtt_ms: 80 },
                CandidatePath::Relay { rtt_ms: 40 }
            ]),
            Some(CandidatePath::Relay { rtt_ms: 40 })
        );
    }

    #[test]
    fn prefers_direct_when_latency_ties() {
        assert_eq!(
            choose_best_path(&[
                CandidatePath::Relay { rtt_ms: 40 },
                CandidatePath::Direct { rtt_ms: 40 }
            ]),
            Some(CandidatePath::Direct { rtt_ms: 40 })
        );
    }
}
