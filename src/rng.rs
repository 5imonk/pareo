use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sha2::{Digest, Sha256};

pub fn hash_u64(parts: &[&str]) -> u64 {
    let mut hasher = Sha256::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            hasher.update(b"|");
        }
        hasher.update(part.as_bytes());
    }
    let digest = hasher.finalize();
    u64::from_le_bytes(digest[..8].try_into().expect("sha256"))
}

pub fn plan_seed(scenario_seed: u64) -> u64 {
    hash_u64(&[&scenario_seed.to_string(), "0", "plan"])
}

pub fn shard_seed(scenario_seed: u64, round_index: u32, lineage_id: &str, shard_index: u32) -> u64 {
    hash_u64(&[
        &scenario_seed.to_string(),
        &round_index.to_string(),
        lineage_id,
        &shard_index.to_string(),
    ])
}

pub fn trial_seed(shard_seed: u64, trial_index: u32, resample_index: u32) -> u64 {
    hash_u64(&[
        &shard_seed.to_string(),
        &trial_index.to_string(),
        &resample_index.to_string(),
    ])
}

pub fn rng_from_seed(seed: u64) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_deterministic_and_distinct() {
        let a = shard_seed(7, 1, "lin-0", 0);
        let b = shard_seed(7, 1, "lin-0", 0);
        let c = shard_seed(7, 1, "lin-1", 0);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(trial_seed(a, 0, 0), trial_seed(a, 0, 1));
    }
}
