//! Single-factor alternatives for the blocked Windows Release probe.
use super::{Error, HashSet, ROW_LIMIT, Revision};

impl Revision {
    pub fn parser_trial(bytes: &[u8], mode: &str) -> Result<Self, Error> {
        let mut seen = HashSet::new();
        match mode {
            // Borrow instead of moving the set so the caller owns it until return.
            "K0" => Self::parse_with(bytes, |line| seen.len() < ROW_LIMIT && seen.insert(line)),
            "K1" => Self::parse(bytes),
            "K2" => Self::decode::<true, false>(bytes, move |line| {
                seen.len() < ROW_LIMIT && seen.insert(line)
            }),
            "K3" => Self::decode::<false, true>(bytes, move |line| {
                seen.len() < ROW_LIMIT && seen.insert(line)
            }),
            _ => Err(Error::Invalid),
        }
    }
}

#[test]
fn parser_controls_keep_v1_contract() {
    use super::{DATA_LIMIT, Digest, Sha256};

    fn v1(body: &str) -> Vec<u8> {
        let hash = Sha256::digest(body.as_bytes());
        format!("{hash:x}\n{body}").into_bytes()
    }

    for mode in ["K0", "K1", "K2", "K3"] {
        for body in [
            "keyink-personal-v1\t0\n",
            "keyink-personal-v1\t2\nA\ta\t甲\nA\ta\t乙\nP\ta\t乙\nH\ta\t甲\n",
        ] {
            let mut bytes = v1(body);
            let parsed = Revision::parser_trial(&bytes, mode).unwrap();
            assert!(parsed.export().unwrap() == bytes);
            bytes[0] ^= 1;
            assert!(Revision::parser_trial(&bytes, mode).is_err());
        }
        for lines in [
            "A\ta\t甲\nA\tb\t乙\nA\ta\t甲\n",
            "A\tb\t乙\nA\ta\t甲\n",
            "Q\ta\t甲\n",
            "A\ta\t甲\r\n",
        ] {
            let bytes = v1(&format!("keyink-personal-v1\t1\n{lines}"));
            assert!(matches!(
                Revision::parser_trial(&bytes, mode),
                Err(Error::Invalid)
            ));
        }
        let large = vec![0; DATA_LIMIT + 1];
        assert!(Revision::parser_trial(&large, mode).is_err());
    }
}
