//! Single-factor alternatives for the blocked Windows Release probe.
use super::{Error, HashSet, ROW_LIMIT, Revision};

impl Revision {
    pub fn parser_trial(bytes: &[u8], mode: &str) -> Result<Self, Error> {
        let mut seen = HashSet::new();
        match mode {
            // Borrow instead of moving the set so the caller owns it until return.
            "K0" => Self::parse_with(bytes, |line| seen.len() < ROW_LIMIT && seen.insert(line)),
            "K1" => Self::parse(bytes),
            "K2" => Self::decode::<true, false, false, false>(bytes, move |line| {
                seen.len() < ROW_LIMIT && seen.insert(line)
            }),
            "K3" => Self::decode::<false, true, false, false>(bytes, move |line| {
                seen.len() < ROW_LIMIT && seen.insert(line)
            }),
            "M1" => Self::decode::<false, false, true, false>(bytes, move |line| {
                seen.len() < ROW_LIMIT && seen.insert(line)
            }),
            "N1" => Self::decode::<false, false, false, true>(bytes, move |line| {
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

    for mode in ["K0", "K1", "K2", "K3", "M1", "N1"] {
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
            "A\ta\t甲\nA\ta\t甲\n",
            "A\ta\t甲\nA\tb\t乙\nA\ta\t丙\n",
            "A\ta\t甲\nQ\ta\t乙\n",
            "A\ta\t甲\nA\ta\t\n",
            "P\ta\t甲\nA\ta\t乙\n",
            "A\tb\t乙\nA\ta\t甲\n",
            "Q\ta\t甲\n",
            "A\ta\t甲\nA\tb\t乙\nQ\tc\t丙\n",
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

#[test]
fn contiguous_pages_and_row_limit() {
    use super::{Digest, Personal, Sha256, buffered, grouped};
    use std::fmt::Write;

    let lines = "A\ta\t甲\nA\taa\t乙\nA\taa\t丙\nP\taa\t乙\nH\taa\t丙\nA\taaa\t丁\n";
    let mut data = Personal::default();
    let visits = grouped(&mut data, lines.lines(), |_| true).unwrap();
    assert_eq!(visits, 3);
    assert_eq!(data.rules().count(), 6);
    let mut staged = Personal::default();
    let flushes = buffered(&mut staged, lines.lines(), |_| true).unwrap();
    assert_eq!(flushes, 3);
    assert_eq!(staged.rules().count(), 6);
    let empty = buffered(&mut Personal::default(), std::iter::empty(), |_| true);
    assert_eq!(empty, Ok(0));
    let mut body = format!("keyink-personal-v1\t1\n{lines}");
    for i in 6..ROW_LIMIT {
        writeln!(body, "A\taaaa\t{i}").unwrap();
    }
    for overflow in [false, true] {
        if overflow {
            body.push_str("A\taaaa\textra\n");
        }
        let hash = Sha256::digest(body.as_bytes());
        let bytes = format!("{hash:x}\n{body}");
        for mode in ["K1", "M1", "N1"] {
            let result = Revision::parser_trial(bytes.as_bytes(), mode);
            if overflow {
                assert!(matches!(result, Err(Error::Invalid)));
            } else {
                let revision = result.unwrap();
                assert_eq!(revision.data().rules().count(), ROW_LIMIT);
                assert!(revision.export().unwrap() == bytes.as_bytes());
            }
        }
    }
}
