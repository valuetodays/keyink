//! Pinned public table only. No desktop, COM registration or input capture.
use keyink_core::rime::parse;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Unique};
use keyink_dict::Package;
use keyink_dict::compiler::{Base, Layer};
use keyink_windows::{Access, Bridge, Key};
use sha2::{Digest, Sha256};
use std::num::NonZeroUsize;
use std::sync::Arc;

fn main() {
    let path = std::env::args_os().nth(1).expect("missing public table");
    let data = std::fs::read(path).expect("read failed");
    let digest = format!("{:x}", Sha256::digest(&data));
    let expected = "f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a";
    assert_eq!(digest, expected);
    let base = Base::new(&parse(&data).unwrap());
    let entries = "code\ttext\tweight\n\t键墨\t1";
    let hash = Sha256::digest(entries.as_bytes());
    let manifest = format!(
        "id='tech'\nversion='1.0.0'\nformat_version=1\nschema='wubi86'\nsource='test'\n\
         license='test'\nentries_sha256='{hash:x}'"
    );
    let pkg = Package::parse(manifest.as_bytes(), entries.as_bytes()).unwrap();
    let layer = Layer::new(&pkg, 1);
    let active = base.compile(&[layer]).unwrap();
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Visible,
    };
    let mut b = Bridge::new(Arc::new(active), NonZeroUsize::MIN, policy);
    let focus = b.focus(Access::Editable);
    let mut output = String::new();
    for cycle in 0..32 {
        for vk in [0x51, 0x56, 0x4c, 0x46] {
            let key = Key::Virtual(vk);
            assert!(b.test(&focus, key));
            assert_eq!(b.press(&focus, key), Outcome::Updated);
        }
        if cycle == 0 {
            b.replace_snapshot(Arc::new(base.compile(&[]).unwrap()));
        }
        let Outcome::Submit(t) = b.press(&focus, Key::Mark(',')) else {
            panic!("missing request");
        };
        let status = b.finish(&focus, &t, |text| {
            output.push_str(text);
            true
        });
        assert_eq!(status, Commit::Applied);
        assert_eq!(b.finish(&focus, &t, |_| panic!()), Commit::Stale);
    }
    assert!(output == format!("键墨，{}", "急转，".repeat(31)));
    println!("P03 verified 32 commits and 32 stale rejections");
}
