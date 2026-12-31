use bytes::BufMut;

const FALSE_POSITIVE_RANGE: f64 = 0.01;

#[derive(Clone)]
pub(crate) struct Bloom {
    bytes: Vec<u8>,
    k: u8,
}

impl Bloom {
    pub fn build(key_hashes: Vec<u32>) -> Self {
        let bits_per_key = bits_per_key(FALSE_POSITIVE_RANGE);
        let k =
            ((bits_per_key as f64 * std::f64::consts::LN_2).round() as usize).clamp(1, 30) as u8;

        let requested_bits = (key_hashes.len() * bits_per_key).max(64);
        let mut bytes = vec![0u8; requested_bits.div_ceil(8)];
        let nbits = bytes.len() * 8;

        for mut hash in key_hashes {
            let delta = hash.rotate_left(15);

            for _ in 0..k {
                let pos = (hash as usize) % nbits;
                bytes[pos / 8] |= 1 << (pos % 8);
                hash = hash.wrapping_add(delta);
            }
        }

        Self { bytes, k }
    }

    pub fn may_contain(&self, mut key_hash: u32) -> bool {
        let nbits = self.bytes.len() * 8;
        let delta = key_hash.rotate_left(15);

        for _ in 0..self.k {
            let pos = (key_hash as usize) % nbits;
            if self.bytes[pos / 8] & (1 << (pos % 8)) == 0 {
                return false;
            }
            key_hash = key_hash.wrapping_add(delta);
        }
        true
    }

    pub fn encode(&self, buf: &mut Vec<u8>) {
        buf.extend_from_slice(&self.bytes);
        buf.put_u8(self.k);
    }

    pub fn decode(buf: &[u8]) -> Self {
        let k = buf[buf.len() - 1];
        let bytes = buf[..buf.len() - 1].to_vec();
        Self { bytes, k }
    }
}

fn bits_per_key(p: f64) -> usize {
    (-(p.ln()) / std::f64::consts::LN_2.powi(2)).ceil() as usize
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn build_and_may_contain_inserted_hashes() {
        let hashes = vec![0, 1, 2, 42, 1_000, u32::MAX];
        let bloom = Bloom::build(hashes.clone());

        for hash in hashes {
            assert!(bloom.may_contain(hash));
        }
    }

    #[test]
    fn encode_decode_roundtrip() {
        let hashes = vec![0, 1, 2, 42, 1_000, u32::MAX];
        let bloom = Bloom::build(hashes.clone());

        let mut buf = Vec::new();
        bloom.encode(&mut buf);
        let decoded = Bloom::decode(&buf);

        assert_eq!(decoded.k, bloom.k);
        assert_eq!(decoded.bytes, bloom.bytes);
        for hash in hashes {
            assert!(decoded.may_contain(hash));
        }
    }
}
